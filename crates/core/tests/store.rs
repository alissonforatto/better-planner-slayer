use std::fs;

use jiff::civil::{Date, date};
use planner_core::plan::{Item, Plan, Status};
use planner_core::settings::{AppState, Provider, Settings, ThemeChoice};
use planner_core::store::{Store, StoreError};

const DAY: Date = date(2026, 3, 10);

fn store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path().join("plans"));
    (dir, store)
}

fn plan(date: Date, title: &str) -> Plan {
    let mut plan = Plan::empty(date);
    plan.entries[0].item = Item {
        title: title.into(),
        end_state: "PR aberto".into(),
        ..Item::default()
    };
    plan
}

fn files(store: &Store) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(store.dir())
        .unwrap()
        .map(|f| f.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn saves_the_plan_and_its_copies_without_leftovers() {
    let (_dir, store) = store();
    let loaded = store.load(DAY).unwrap();
    assert!(!loaded.revision.exists());

    let mut p = plan(DAY, "Entregar o relatório");
    let first = store.save(&p, &loaded.revision).unwrap();
    assert_eq!(files(&store), ["2026-03-10.json", "2026-03-10.md"]);
    assert_eq!(first, store.revision(DAY).unwrap());

    p.entries[0].set_status(Status::Done);
    let second = store.save(&p, &first).unwrap();
    assert_ne!(first, second);
    assert_eq!(files(&store), ["2026-03-10-review.md", "2026-03-10.json", "2026-03-10.md"]);
    assert!(
        fs::read_to_string(store.dir().join("2026-03-10.md"))
            .unwrap()
            .contains("1. Entregar o relatório\n")
    );
    assert!(
        fs::read_to_string(store.dir().join("2026-03-10-review.md"))
            .unwrap()
            .contains("✅ feito")
    );
    let reloaded = store.load(DAY).unwrap();
    assert_eq!(reloaded.revision, second);
    assert_eq!(serde_json::to_string(&reloaded.plan).unwrap(), serde_json::to_string(&p).unwrap());
}

#[test]
fn a_change_by_another_program_is_never_overwritten() {
    let (_dir, store) = store();
    let base = store.save(&plan(DAY, "mine"), &store.load(DAY).unwrap().revision).unwrap();
    let path = store.dir().join("2026-03-10.json");
    let theirs = fs::read_to_string(&path).unwrap().replace("mine", "theirs");
    fs::write(&path, &theirs).unwrap();
    let md = fs::read_to_string(store.dir().join("2026-03-10.md")).unwrap();

    assert!(matches!(store.save(&plan(DAY, "mine again"), &base), Err(StoreError::Conflict(d)) if d == DAY));
    assert_eq!(fs::read_to_string(&path).unwrap(), theirs);
    assert_eq!(fs::read_to_string(store.dir().join("2026-03-10.md")).unwrap(), md);

    // A file that appeared since an empty load, or vanished since a save, is a conflict too.
    let (_dir2, fresh) = self::store();
    let empty = fresh.load(DAY).unwrap().revision;
    fresh.save(&plan(DAY, "first"), &empty).unwrap();
    assert!(matches!(fresh.save(&plan(DAY, "second"), &empty), Err(StoreError::Conflict(_))));
    fs::remove_file(&path).unwrap();
    assert!(matches!(store.save(&plan(DAY, "mine"), &base), Err(StoreError::Conflict(_))));
}

#[test]
fn a_corrupt_file_is_an_error_and_is_left_alone() {
    let (_dir, store) = store();
    fs::create_dir_all(store.dir()).unwrap();
    let path = store.dir().join("2026-03-10.json");
    fs::write(&path, "{\"date\": \"2026-03-10\", ").unwrap();
    let Err(error) = store.load(DAY) else {
        panic!("loaded a corrupt file")
    };
    assert!(matches!(error, StoreError::Unreadable { .. }));
    assert!(error.to_string().starts_with("Não foi possível ler "), "{error}");
    let base = store.revision(DAY).unwrap();
    assert!(base.exists());
    assert_eq!(fs::read_to_string(&path).unwrap(), "{\"date\": \"2026-03-10\", ");
}

#[test]
fn a_failed_save_keeps_the_base_revision_usable() {
    let (_dir, store) = store();
    let base = store.save(&plan(DAY, "v1"), &store.load(DAY).unwrap().revision).unwrap();
    let copy = store.dir().join("2026-03-10.md");
    fs::remove_file(&copy).unwrap();
    fs::create_dir(&copy).unwrap();
    assert!(matches!(store.save(&plan(DAY, "v2"), &base), Err(StoreError::Unwritable { .. })));
    assert_eq!(files(&store), ["2026-03-10.json", "2026-03-10.md"]);
    fs::remove_dir(&copy).unwrap();
    store.save(&plan(DAY, "v2"), &base).unwrap();
}

#[test]
fn a_file_copied_from_another_day_saves_to_its_own_day() {
    let (_dir, store) = store();
    let yesterday = date(2026, 3, 9);
    store
        .save(&plan(yesterday, "ontem"), &store.load(yesterday).unwrap().revision)
        .unwrap();
    let source = store.dir().join("2026-03-09.json");
    fs::copy(&source, store.dir().join("2026-03-10.json")).unwrap();
    let before = fs::read_to_string(&source).unwrap();

    let loaded = store.load(DAY).unwrap();
    assert_eq!(loaded.plan.date, DAY);
    store.save(&loaded.plan, &loaded.revision).unwrap();
    assert_eq!(fs::read_to_string(&source).unwrap(), before);
}

#[test]
fn previous_skips_today_later_days_and_unreadable_files() {
    let (_dir, store) = store();
    assert!(store.previous(DAY).is_none());
    for (day, title) in [(date(2026, 3, 6), "sexta"), (DAY, "hoje"), (date(2026, 3, 11), "amanhã")] {
        store.save(&plan(day, title), &store.load(day).unwrap().revision).unwrap();
    }
    fs::write(store.dir().join("2026-03-09.json"), "not json").unwrap();
    fs::write(store.dir().join("notes.json"), "{}").unwrap();
    assert_eq!(store.previous(DAY).unwrap().entries[0].item.title, "sexta");
}

#[test]
fn settings_and_state_round_trip() {
    let (_dir, store) = store();
    let settings = Settings {
        user: "Pessoa Exemplo".into(),
        repo: "~/reviews".into(),
        provider: Provider::Claude,
    };
    store.save_settings(&settings).unwrap();
    let loaded = store.load_settings().unwrap();
    assert!(loaded.configured);
    assert_eq!(loaded.settings, settings);
    let path = store.dir().join(".plannerslayer.json");
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "{\n  \"user\": \"Pessoa Exemplo\",\n  \"repo\": \"~/reviews\",\n  \"provider\": \"claude\"\n}"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
    }
    assert!(
        store
            .save_settings(&Settings {
                user: "  ".into(),
                ..settings.clone()
            })
            .is_err()
    );

    assert_eq!(store.load_state(), AppState::default());
    for theme in [
        ThemeChoice::System,
        ThemeChoice::Light,
        ThemeChoice::Dark,
        ThemeChoice::Dracula,
        ThemeChoice::Nord,
        ThemeChoice::Cyberpunk,
        ThemeChoice::Matrix,
        ThemeChoice::Solarized,
        ThemeChoice::Candy,
        ThemeChoice::Blueprint,
        ThemeChoice::Slayer,
        ThemeChoice::Gruvbox,
        ThemeChoice::TokyoNight,
        ThemeChoice::RosePine,
        ThemeChoice::Newsprint,
    ] {
        use planner_core::settings::Sidebar;
        for sidebar in [Sidebar::Theme, Sidebar::Left, Sidebar::Right] {
            let state = AppState {
                theme,
                sidebar,
                copied_on: Some(DAY),
            };
            store.save_state(&state).unwrap();
            assert_eq!(store.load_state(), state);
        }
    }
    assert_eq!(files(&store), [".plannerslayer-native.json", ".plannerslayer.json"]);

    fs::write(&path, "{").unwrap();
    assert!(matches!(store.load_settings(), Err(StoreError::Unreadable { .. })));
}

#[test]
fn first_run_is_not_configured() {
    let (_dir, store) = store();
    assert!(!store.load_settings().unwrap().configured);
    assert!(!store.dir().exists());
}

#[test]
fn daily_is_only_on_weekdays() {
    let (_dir, store) = store();
    for day in 9..=15 {
        let plan = store.load(date(2026, 3, day)).unwrap().plan;
        if day <= 13 {
            assert_eq!(plan.meetings.len(), 1);
            assert_eq!((plan.meetings[0].name.as_str(), plan.meetings[0].minutes), ("Daily", 30));
        } else {
            assert!(plan.meetings.is_empty());
        }
    }
}

#[test]
fn weekly_edits_preserve_saved_days_and_one_off_durations() {
    use planner_core::schedule::Schedule;
    let (_dir, store) = store();
    let mut today = store.load(DAY).unwrap();
    today.plan.meetings[0].name = "  DAILY ".into();
    today.plan.meetings[0].minutes = 15;
    store.save(&today.plan, &today.revision).unwrap();
    let base = store.load_schedule().unwrap();
    assert!(base.missing(DAY, &today.plan.meetings).is_empty());
    let empty = Schedule(vec![]);
    store.save_schedule(&empty, &base).unwrap();
    assert_eq!(store.load(DAY).unwrap().plan.meetings[0].minutes, 15);
    assert!(store.load(date(2026, 3, 11)).unwrap().plan.meetings.is_empty());
    assert!(store.save_schedule(&base, &base).is_err());
    assert_eq!(store.load_schedule().unwrap(), empty);
}

#[test]
fn weekly_validation_rejects_ambiguous_days_and_broken_data() {
    let (_dir, store) = store();
    let base = store.load_schedule().unwrap();
    let mut edited = base.clone();
    edited.0.push(edited.0[0].clone());
    assert!(edited.validate().is_err());
    edited.0[1].days = [false; 7];
    assert!(edited.validate().is_err());
    edited.0[1].days[6] = true;
    edited.0[1].minutes = 45;
    store.save_schedule(&edited, &base).unwrap();
    assert_eq!(store.load(date(2026, 3, 15)).unwrap().plan.meetings[0].minutes, 45);
    let file = store.dir().join(".plannerslayer-meetings.json");
    fs::write(&file, "oops").unwrap();
    assert!(store.save_schedule(&base, &edited).is_err());
    assert_eq!(fs::read_to_string(file).unwrap(), "oops");
}
