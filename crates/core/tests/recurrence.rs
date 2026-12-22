use jiff::civil::date;
use planner_core::{
    checks::{Field, bot_report, check_plan},
    plan::{Plan, Status},
    repo::Quality,
    schedule::{Frequency, Routine, Schedule, Template},
    store::Store,
};

fn friday(frequency: Frequency) -> Template {
    Template {
        frequency,
        name: "Conferir inventário".into(),
        days: [false, false, false, false, true, false, false],
        minutes: 30,
        outcome: "Planilha de estoque atualizada".into(),
        validation: "Comparar as contagens".into(),
        url: String::new(),
    }
}

#[test]
fn first_friday_preview_crosses_years() {
    let row = friday(Frequency::First);
    let dates = row.upcoming(date(2026, 12, 4)).take(3).collect::<Vec<_>>();
    assert_eq!(dates, [date(2026, 12, 4), date(2027, 1, 1), date(2027, 2, 5)]);
    assert!(!row.occurs(date(2026, 12, 11)));
}

#[test]
fn fifth_skips_short_months_while_last_always_matches() {
    let fifth = friday(Frequency::Fifth);
    let last = friday(Frequency::Last);
    assert!(!fifth.occurs(date(2026, 2, 27)));
    assert!(last.occurs(date(2026, 2, 27)));
    assert_eq!(fifth.upcoming(date(2026, 2, 1)).next(), Some(date(2026, 5, 29)));
    assert!(!last.occurs(date(2026, 5, 22)));
    assert!(last.occurs(date(2026, 5, 29)));
    assert!(Schedule(vec![last.clone(), fifth]).validate().is_err());
    assert!(Schedule(vec![friday(Frequency::First), last]).validate().is_ok());
}

#[test]
fn old_weekly_json_keeps_weekdays() {
    let schedule: Schedule =
        serde_json::from_str(r#"[{"name":"Daily","minutes":30,"days":[true,true,true,true,true,false,false]}]"#).unwrap();
    assert_eq!(schedule, Schedule::default());
}

#[test]
fn tasks_only_seed_new_days_and_never_carry_review_state() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path());
    let task = Schedule(vec![friday(Frequency::First)]);
    let old = store.load(date(2026, 2, 6)).unwrap();
    store.save(&old.plan, &old.revision).unwrap();
    store.save_routine(Routine::Tasks, &task, &Schedule(vec![])).unwrap();
    assert!(store.load(old.plan.date).unwrap().plan.entries[0].item.is_blank());
    let mut march = store.load(date(2026, 3, 6)).unwrap().plan;
    assert_eq!(march.entries.len(), 1);
    assert_eq!(march.totals().day(), 60);
    march.entries[0].set_done(true);
    march.entries[0].item.timebox_min = 15;
    task.fill_tasks(&mut march);
    assert_eq!(march.entries.len(), 1);
    assert_eq!(march.entries[0].item.timebox_min, 15);
    assert_eq!(march.entries[0].review.status, Status::Done);
    let april = store.load(date(2026, 4, 3)).unwrap().plan;
    assert_eq!(april.entries[0].review.status, Status::Unset);
    assert_eq!(april.entries[0].item.timebox_min, 30);
    assert!(store.load(date(2026, 4, 10)).unwrap().plan.entries[0].item.is_blank());
}

#[test]
fn estimate_uses_current_contents_and_supports_linkless_deliverables() {
    let mut plan = Plan::empty(date(2026, 3, 6));
    let grade = |p: &Plan| bot_report(p, &check_plan(p));
    assert_eq!(grade(&plan).quality, Quality::Weak);
    Schedule(vec![friday(Frequency::First)]).fill_tasks(&mut plan);
    assert_eq!(grade(&plan).quality, Quality::Strong);
    plan.entries[0].item.validation.clear();
    let report = grade(&plan);
    assert_eq!(report.quality, Quality::Adequate);
    assert_eq!(report.feedback[0].field, Some(Field::Validation));
    plan.entries[0].item.end_state.clear();
    assert_eq!(grade(&plan).quality, Quality::Weak);
}
