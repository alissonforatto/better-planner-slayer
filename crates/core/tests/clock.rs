use jiff::civil::{date, time};
use planner_core::clock::*;

#[test]
fn deadline_states_and_labels() {
    let at = |h, m| DeadlineState::at(time(h, m, 0, 0));
    assert_eq!(at(8, 40), DeadlineState::Ahead { left: 80 });
    assert_eq!(at(9, 44), DeadlineState::Ahead { left: 16 });
    assert_eq!(at(9, 45), DeadlineState::Close { left: 15 });
    assert_eq!(at(9, 59), DeadlineState::Close { left: 1 });
    assert_eq!(at(10, 0), DeadlineState::Late { by: 0 });
    assert_eq!(at(8, 40).label(), "faltam 1h20");
    assert_eq!(at(10, 0).label(), "10:00 passou");
    assert_eq!(at(10, 25).label(), "10:00 passou há 25 min");
    assert_eq!(at(11, 59).label(), "10:00 passou há 1h59");
    assert_eq!(at(12, 0).label(), "10:00 passou");
    assert_eq!(minutes_to_deadline(time(9, 59, 59, 0)), 1);
}

#[test]
fn reminder_boundaries_on_a_weekday() {
    let due = |h, m, last| reminder_due(date(2026, 3, 10).at(h, m, 0, 0), last);
    assert_eq!(due(9, 29, None), None);
    assert_eq!(due(9, 30, None), Some(Reminder::ThirtyMinutes));
    assert_eq!(due(9, 49, None), Some(Reminder::ThirtyMinutes));
    assert_eq!(due(9, 50, None), Some(Reminder::TenMinutes));
    assert_eq!(due(9, 55, None), Some(Reminder::TenMinutes));
    assert_eq!(due(10, 0, None), Some(Reminder::Late));
    assert_eq!(due(10, 30, None), Some(Reminder::Late));
    assert_eq!(due(10, 31, None), None);
}

#[test]
fn each_reminder_shows_once_and_none_on_weekends() {
    let day = date(2026, 3, 10);
    let mut shown = None;
    let mut seen = Vec::new();
    for minute in 0..24 * 60 {
        if let Some(reminder) = reminder_due(day.at((minute / 60) as i8, (minute % 60) as i8, 0, 0), shown) {
            seen.push(reminder);
            shown = Some(reminder);
        }
    }
    assert_eq!(seen, [Reminder::ThirtyMinutes, Reminder::TenMinutes, Reminder::Late]);
    for weekend in [date(2026, 3, 14), date(2026, 3, 15)] {
        assert_eq!(reminder_due(weekend.at(9, 55, 0, 0), None), None);
    }
}

#[test]
fn formats_minutes_and_days_like_the_web_app() {
    assert_eq!([0, 45, 120, 150, 65].map(fmt_minutes), ["0 min", "45 min", "2h", "2h30", "1h05"]);
    let today = date(2026, 12, 22);
    assert_eq!(fmt_day_short(date(2026, 12, 21), today), "seg., 21 de dez.");
    assert_eq!(fmt_day_long(date(2026, 12, 21), today), "segunda-feira, 21 de dezembro");
    assert_eq!(fmt_day_short(date(2025, 3, 1), today), "sáb., 1 de mar. de 2025");
    assert_eq!(fmt_day_long(date(2025, 5, 4), today), "domingo, 4 de maio de 2025");
}
