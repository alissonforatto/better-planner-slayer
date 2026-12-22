//! A small synthetic review repository, built in a temp dir.

use std::fs;
use std::path::Path;
use std::process::Command;

use jiff::civil::{Date, date};
use planner_core::plan::{Item, Plan, Status};
use planner_core::repo::{CarrySource, Quality, load_context, pull, rubric};
use planner_core::settings::{Provider, Settings};
use planner_core::store::Store;

const DAY: Date = date(2026, 3, 10);

fn write(root: &Path, path: &str, contents: &str) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, contents).unwrap();
}

fn settings(repo: &Path, user: &str) -> Settings {
    Settings {
        user: user.into(),
        repo: repo.display().to_string(),
        provider: Provider::None,
    }
}

/// Seconds since the epoch for a Brasília wall-clock time (UTC-3).
fn ts(day: i8, hour: i8, minute: i8) -> String {
    let at = date(2026, 3, day).at(hour + 3, minute, 0, 0);
    format!("{}.000100", at.to_zoned(jiff::tz::TimeZone::UTC).unwrap().timestamp().as_second())
}

fn build(root: &Path) {
    write(
        root,
        "portfolio.json",
        r#"{"analyses": {"groups": [{"targets": [
          {"id": "old", "status": "archived", "analysisConfig": {"channels": [{"id": "C0", "users": [{"id": "U1", "name": "Pessoa Exemplo"}]}]}},
          {"id": "alpha", "name": "Alpha", "status": "active", "analysisConfig": {"channels": [{"id": "C1", "name": "proj-alpha", "users": [{"id": "U1", "name": "Pessoa Exemplo", "role": "dev"}]}]}},
          {"id": "beta", "analysisConfig": {"channels": [{"id": "C2", "users": [{"id": "U1", "name": "Pessoa Exemplo"}]}]}}
        ]}]}}"#,
    );
    write(
        root,
        "reports/2026-03-05/alpha.md",
        "# Report\n\n## User: Outra [U9]\n- Planning quality: ✅ strong\n\n## User: Pessoa [U1]\n- Plan submitted: ❌ no; nothing posted\n\n# Team Summary\n- Planning coaching: not yours\n",
    );
    write(
        root,
        "reports/2026-03-06/alpha.md",
        "## User: Pessoa [U1]\n- Plan submitted: ✅ yes [evidence](https://example.com/m/1)\n- Submitted on time: ❌ no (10:12)\n- Planning quality: ⚠️ weak — vague\n- Planning coaching: Nomeie a [evidência](https://example.com/e) esperada.\n",
    );
    write(
        root,
        "reports/2026-03-09/alpha.md",
        "## User: Outra [U9]\n- Plan submitted: ✅ yes\n",
    );
    write(
        root,
        "reports/2026-03-09/beta.md",
        "## User: Pessoa [U1]\n- Planning quality: ✅ strong\n",
    );
    write(
        root,
        "reports/latest/alpha.md",
        "## User: Pessoa [U1]\n- Planning quality: ✅ strong\n",
    );

    let older =
        serde_json::json!({"memory_date": "2026-03-05", "users": [{"user": {"id": "U1"}, "open_items": [{"description": "velho"}]}]});
    let newer = serde_json::json!({"memory_date": "2026-03-06", "users": [
        {"user": {"id": "U9"}},
        {"user": {"id": "U1"},
         "planning_stats": {"plans_expected": 5, "plans_submitted": "4", "plans_on_time": 3, "late_plan_count": "1", "reviews_submitted": 2, "missing_review_count": 3, "average_predictability": 72.5},
         "open_items": [
            {"description": "Fechar [ABC-7](https://example.com/ABC-7)", "status": "open", "carry_over_count": 2, "last_known_next_step": "pedir review"},
            {"description": "já feito", "status": "done", "carry_over_count": "1"},
            {"description": "largado", "status": "dropped", "last_known_next_step": null}],
         "persistent_blockers": [{"description": "ignored"}],
         "coaching_opportunities": [{"description": "Use timeboxes"}],
         "planning_patterns": [{"description": "Planos curtos"}],
         "positive_patterns": [{"description": "Valida no CI"}]}]});
    let message = |ts: &str, thread: Option<&str>, user: &str, text: &str| serde_json::json!({"ts": ts, "threadTs": thread, "userId": user, "text": text});
    let state = serde_json::json!({"version": "1", "runs": [
        {"memories": [{"content": older}], "evidenceMessages": [message(&ts(5, 9, 30), None, "U1", "plano antigo")]},
        {"memories": [{"content": newer.to_string()}], "modelOutputs": [{"huge": true}], "evidenceMessages": [
            message(&ts(6, 9, 41), None, "U1", "plano de sexta"),
            message(&ts(9, 15, 0), Some(&ts(6, 9, 41)), "U1", "resposta na thread"),
            message(&ts(9, 16, 0), None, "U9", "de outra pessoa")]},
    ]});
    write(root, "state/alpha.json", &state.to_string());

    write(
        root,
        "DAY_INSTRUCTIONS.md",
        "intro\n### Planning Window\nbefore 10:00\n### Collaboration\nskip\n#### 3. Identify the Quality of a Plan\nstrong means verifiable\n#### 4. Next\nskip\n##### Reviews\nreview rules\n##### Completion\nskip\n",
    );
    write(root, "custom-prompts/alpha.md", "Prefer small items.\n");
}

#[test]
fn reads_the_owner_from_the_repository() {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path().join("reviews");
    build(&repo);
    let store = Store::new(dir.path().join("plans"));
    let mut yesterday = Plan::empty(date(2026, 3, 9));
    yesterday.entries[0].item = Item {
        title: "Concluído".into(),
        end_state: "x".into(),
        ..Item::default()
    };
    yesterday.entries[0].set_status(Status::Done);
    yesterday.add_item(Item {
        title: "Pendente".into(),
        url: "example.com/1".into(),
        end_state: "PR aberto".into(),
        ..Item::default()
    });
    yesterday.add_item(Item {
        title: "Parcial".into(),
        ..Item::default()
    });
    yesterday.entries[2].review.next = "terminar".into();
    store.save(&yesterday, &store.load(yesterday.date).unwrap().revision).unwrap();

    let context = load_context(&settings(&repo, "pessoa exemplo"), &store, DAY).unwrap();

    let tracked = context.tracked.unwrap();
    assert_eq!((tracked.user_id.as_str(), tracked.name.as_str()), ("U1", "Pessoa Exemplo"));
    assert_eq!((tracked.target_id.as_str(), tracked.channel.as_str()), ("alpha", "proj-alpha"));
    assert_eq!(tracked.other_targets, ["beta"]);

    let [first, second] = &context.reviews[..] else {
        panic!("{:?}", context.reviews)
    };
    assert_eq!((first.date, first.submitted, first.on_time), (date(2026, 3, 5), false, None));
    assert_eq!((&first.quality, first.coaching.as_str()), (&Quality::Other(String::new()), ""));
    assert_eq!(
        (second.date, second.submitted, second.on_time),
        (date(2026, 3, 6), true, Some(false))
    );
    assert_eq!(
        (&second.quality, second.coaching.as_str()),
        (&Quality::Weak, "Nomeie a [evidência] esperada.")
    );

    let memory = context.memory.unwrap();
    assert_eq!(memory.date, "2026-03-06");
    assert_eq!(
        (memory.stats.plans_submitted, memory.stats.late_plans, memory.stats.missing_reviews),
        (Some(4), Some(1), Some(3))
    );
    assert_eq!(memory.stats.average_predictability.as_deref(), Some("72.5"));
    assert_eq!(memory.open_items[0].description, "Fechar ABC-7");
    assert_eq!(
        (memory.open_items[0].carry_over_count, memory.open_items[1].carry_over_count),
        (2, 1)
    );
    assert_eq!((memory.coaching.len(), memory.patterns.len(), memory.positive.len()), (1, 1, 1));

    // The last two days with messages are 6 and 9; the newest top-level one is from the 6th.
    let posted = context.last_posted.unwrap();
    assert_eq!((posted.at.as_str(), posted.text.as_str()), ("2026-03-06 09:41", "plano de sexta"));

    let carry: Vec<_> = context
        .carry
        .iter()
        .map(|c| (c.title.as_str(), c.source, c.note.as_str()))
        .collect();
    assert_eq!(
        carry,
        [
            ("Pendente", CarrySource::Plan(date(2026, 3, 9)), "PR aberto"),
            ("Parcial", CarrySource::Plan(date(2026, 3, 9)), "terminar"),
            ("Fechar ABC-7", CarrySource::BotMemory, "pedir review"),
        ]
    );
}

#[test]
fn without_a_repository_only_the_previous_plan_carries_over() {
    let dir = tempfile::tempdir().unwrap();
    let context = load_context(&Settings::default(), &Store::new(dir.path()), DAY).unwrap();
    assert!(context.tracked.is_none() && context.memory.is_none() && context.last_posted.is_none());
    assert!(context.reviews.is_empty() && context.carry.is_empty());
}

#[test]
fn an_unknown_owner_is_named_in_the_error() {
    let dir = tempfile::tempdir().unwrap();
    build(dir.path());
    let error = load_context(&settings(dir.path(), "Ninguém"), &Store::new(dir.path()), DAY).unwrap_err();
    assert_eq!(
        error.to_string(),
        "Usuário \"Ninguém\" não encontrado em portfolio.json. Confira o nome ou ID do Slack."
    );
}

#[test]
fn the_rubric_keeps_only_the_quality_sections() {
    let dir = tempfile::tempdir().unwrap();
    build(dir.path());
    assert_eq!(
        rubric(dir.path(), "alpha").unwrap(),
        "#### 3. Identify the Quality of a Plan\nstrong means verifiable\n\n##### Reviews\nreview rules\n\n### Planning Window\nbefore 10:00\n\n## Project-specific instructions\nPrefer small items."
    );
}

#[test]
fn pull_fast_forwards_and_reports_failures_in_portuguese() {
    let dir = tempfile::tempdir().unwrap();
    let git = |cwd: &Path, args: &[&str]| {
        let status = Command::new("git")
            .current_dir(cwd)
            .args([
                "-c",
                "user.name=Teste",
                "-c",
                "user.email=teste@example.com",
                "-c",
                "init.defaultBranch=main",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(status.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&status.stderr));
    };
    let origin = dir.path().join("origin");
    fs::create_dir(&origin).unwrap();
    git(&origin, &["init", "-q"]);
    git(&origin, &["commit", "-q", "--allow-empty", "-m", "one"]);
    git(dir.path(), &["clone", "-q", "origin", "clone"]);
    write(&origin, "new.md", "novo");
    git(&origin, &["add", "new.md"]);
    git(&origin, &["commit", "-q", "-m", "two"]);

    let clone = dir.path().join("clone");
    pull(&settings(&clone, "x")).unwrap();
    assert!(clone.join("new.md").exists());

    let error = pull(&settings(&dir.path().join("missing"), "x")).unwrap_err();
    assert!(error.to_string().starts_with("Não foi possível atualizar."));
    assert_eq!(
        pull(&Settings::default()).unwrap_err().to_string(),
        "Configure o repositório primeiro."
    );
}
