use jiff::civil::date;
use planner_core::checks::{Field, check_plan};
use planner_core::clock::fmt_day_long;
use planner_core::i18n::{Language, language, set_language};
use planner_core::message::{plan_message, review_message};
use planner_core::plan::Plan;
use planner_core::store::StoreError;

#[test]
fn locale_applies_to_generated_text_and_preserves_plan_content() {
    let day = date(2026, 12, 21);
    let today = date(2027, 1, 1);
    assert_eq!(language(), Language::Pt);
    assert_eq!(fmt_day_long(day, today), "segunda-feira, 21 de dezembro de 2026");

    set_language(Language::En);
    let mut plan = Plan::empty(day);
    assert!(plan.greeting.contains("planning"));
    assert!(!check_plan(&plan).general.iter().any(|check| check.field == Some(Field::Greeting)));
    plan.greeting = "Let me explain".into();
    assert!(check_plan(&plan).general.iter().any(|check| check.field == Some(Field::Greeting)));
    plan.greeting = "Meu planejamento".into();
    plan.entries[0].item.title = "Inventário".into();
    plan.entries[0].item.validation = "Comparar os totais".into();
    plan.learning = "Conferir os totais antes de publicar".into();
    let message = plan_message(&plan).mrkdwn();
    assert!(message.contains("Meu planejamento"));
    assert!(message.contains("Inventário"));
    assert!(message.contains("Validation:"));
    assert!(message.contains("Comparar os totais"));
    assert!(review_message(&plan).unwrap().mrkdwn().contains("Daily review:"));
    assert_eq!(fmt_day_long(day, today), "Monday, December 21, 2026");
    assert_eq!(
        StoreError::Conflict(day).to_string(),
        "The plan for 2026-12-21 changed outside the app."
    );

    set_language(Language::Pt);
    assert!(plan_message(&plan).mrkdwn().contains("Validação:"));
}

#[test]
fn language_preference_round_trips_without_settings() {
    let directory = tempfile::tempdir().unwrap();
    let store = planner_core::store::Store::new(directory.path());
    assert_eq!(store.load_language(), Language::Pt);
    store.save_language(Language::En).unwrap();
    let reopened = planner_core::store::Store::new(directory.path());
    assert_eq!(reopened.load_language(), Language::En);
    assert!(!reopened.load_settings().unwrap().configured);

    reopened.save_language(Language::Pt).unwrap();
    assert_eq!(store.load_language(), Language::Pt);
}
