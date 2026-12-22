use jiff::civil::date;
use planner_core::ai::Draft;
use planner_core::plan::{Item, Meeting, Plan, Status};

fn plan(titles: &[&str]) -> Plan {
    let mut plan = Plan::empty(date(2026, 3, 10));
    plan.entries.clear();
    for title in titles {
        plan.add_item(Item {
            title: (*title).into(),
            ..Item::default()
        });
    }
    plan
}

fn titles(plan: &Plan) -> Vec<&str> {
    plan.entries.iter().map(|e| e.item.title.as_str()).collect()
}

#[test]
fn entries_move_within_the_list() {
    let mut p = plan(&["a", "b", "c"]);
    let a = p.entries[0].id;
    assert!(!p.move_entry(a, -1));
    assert!(p.move_entry(a, 1));
    assert_eq!(titles(&p), ["b", "a", "c"]);
    assert!(p.move_entry(a, 1));
    assert!(!p.move_entry(a, 1));
    assert_eq!(titles(&p), ["b", "c", "a"]);
}

#[test]
fn removed_rows_come_back_where_they_were() {
    let mut p = plan(&["a", "b", "c"]);
    let b = p.entries[1].id;
    let daily = p.meetings[0].id;
    let entry = p.remove_entry(b).unwrap();
    let meeting = p.remove_meeting(daily).unwrap();
    assert_eq!(titles(&p), ["a", "c"]);
    assert!(p.meetings.is_empty() && p.remove_entry(b).is_none());
    p.restore(entry);
    p.restore(meeting);
    assert_eq!(titles(&p), ["a", "b", "c"]);
    assert_eq!((p.entries[1].id, p.meetings[0].name.as_str()), (b, "Daily"));
}

#[test]
fn unticking_restores_the_earlier_status() {
    let mut p = plan(&["a"]);
    let e = &mut p.entries[0];
    e.set_status(Status::Partial);
    e.set_done(true);
    e.set_done(true);
    assert_eq!(e.review.status, Status::Done);
    e.set_done(false);
    assert_eq!(e.review.status, Status::Partial);
}

#[test]
fn a_draft_replaces_the_plan_and_resets_reviews() {
    let mut p = plan(&["old"]);
    p.entries[0].set_status(Status::Done);
    p.learning = "kept".into();
    let empty = Draft {
        greeting: String::new(),
        items: vec![],
        meetings: vec![],
        changes: vec![],
        questions: vec![],
    };
    let greeting = p.greeting.clone();
    empty.apply_to(&mut p);
    assert_eq!(
        (titles(&p), p.greeting.as_str(), p.meetings.len()),
        (vec!["old"], greeting.as_str(), 0)
    );
    assert_eq!(p.entries[0].review.status, Status::Unset);

    let full = Draft {
        greeting: "Segue o planejamento".into(),
        items: vec![Item {
            title: "new".into(),
            ..Item::default()
        }],
        meetings: vec![Meeting::new("Sync", 15)],
        ..empty
    };
    full.apply_to(&mut p);
    assert_eq!(
        (titles(&p), p.greeting.as_str(), p.learning.as_str()),
        (vec!["new"], "Segue o planejamento", "kept")
    );
    assert_eq!((p.meetings[0].name.as_str(), p.meetings[0].minutes), ("Sync", 15));
}
