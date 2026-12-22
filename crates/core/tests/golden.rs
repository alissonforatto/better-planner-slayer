//! Compares the core with what the web app and a real Chromium clipboard produced for the same synthetic plans.

use planner_core::checks::{Check, Field, Severity, check_plan, check_review};
use planner_core::message::{Message, plan_message, progress_message, review_message};
use planner_core::plan::Plan;
use serde_json::{Value, json};

#[test]
fn matches_the_web_app() {
    let cases: serde_json::Map<String, Value> = serde_json::from_str(include_str!("golden/cases.json")).expect("golden file");
    let mut failures = Vec::new();
    for (name, expected) in &cases {
        for mismatch in compare(expected) {
            failures.push(format!("[{name}] {mismatch}"));
        }
    }
    println!("golden: {} cases, {} mismatches", cases.len(), failures.len());
    assert!(!cases.is_empty());
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

fn compare(expected: &Value) -> Vec<String> {
    let mut out = Vec::new();
    let mut same = |what: &str, got: Value, want: &Value| {
        if got != *want {
            out.push(format!("{what}\n  want: {want}\n  got:  {got}"));
        }
    };
    let saved = expected["saved"].as_str().expect("saved");
    let plan: Plan = serde_json::from_str(saved).expect("the saved plan parses");
    same("saved", json!(serde_json::to_string_pretty(&plan).unwrap()), &expected["saved"]);

    for (key, message) in [
        ("plan", Some(plan_message(&plan))),
        ("review", review_message(&plan)),
        ("progress", progress_message(&plan)),
    ] {
        let want = &expected[key];
        let got = message.filter(|m| !want.is_null() || !m.html().is_empty());
        match (got, want.is_null()) {
            (None, true) => {}
            (None, false) => same(key, Value::Null, want),
            (Some(m), true) => same(key, rendered(&m), want),
            (Some(m), false) => {
                for (format, value) in rendered(&m).as_object().unwrap() {
                    same(&format!("{key}.{format}"), value.clone(), &want[format]);
                }
            }
        }
    }

    let index_of = |check: &Check| plan.entries.iter().position(|e| Some(e.id) == check.entry);
    let pending = check_plan(&plan);
    same(
        "pending.general",
        pending.general.iter().map(|c| check_json(c, None)).collect(),
        &expected["pending"]["general"],
    );
    let items: Vec<Value> = pending
        .items
        .iter()
        .map(|(id, checks)| {
            json!({
                "index": plan.entries.iter().position(|e| e.id == *id),
                "checks": checks.iter().map(|c| check_json(c, None)).collect::<Vec<_>>(),
            })
        })
        .collect();
    same("pending.items", json!(items), &expected["pending"]["items"]);
    same("pending.count", json!(pending.count()), &expected["pending"]["count"]);

    // The web app reports a complete review as a single "ok" entry; here it is an empty list.
    let want: Vec<Value> = expected["checkReview"]
        .as_array()
        .expect("checkReview")
        .iter()
        .filter(|c| c["level"] != "ok")
        .cloned()
        .collect();
    same(
        "checkReview",
        check_review(&plan).iter().map(|c| check_json(c, index_of(c))).collect(),
        &json!(want),
    );

    let p = plan.progress();
    same(
        "todo",
        json!({"done": p.done, "total": p.total, "doneMin": p.done_min, "totalMin": p.total_min}),
        &expected["todo"],
    );
    out
}

fn rendered(message: &Message) -> Value {
    json!({"html": message.html(), "mrkdwn": message.mrkdwn(), "plain": message.plain()})
}

fn check_json(check: &Check, index: Option<usize>) -> Value {
    let level = match check.severity {
        Severity::Warn => "warn",
        Severity::Error => "error",
    };
    let mut out = json!({"level": level, "text": check.text});
    if let Some(field) = check.field {
        out["field"] = json!(match field {
            Field::Greeting => "greeting",
            Field::Title => "title",
            Field::Url => "url",
            Field::Timebox => "timeboxMin",
            Field::EndState => "endState",
            Field::Validation => "validation",
            Field::Risk => "risk",
            Field::Status => "status",
            Field::Note => "note",
            Field::Next => "next",
            Field::Learning => "learning",
        });
    }
    if let Some(index) = index {
        out["index"] = json!(index);
    }
    out
}
