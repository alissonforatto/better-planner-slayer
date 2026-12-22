//! Brasília time, the 10:00 deadline and pt-BR formatting.

use jiff::civil::{Date, Time};

pub const TZ: &str = "America/Sao_Paulo";
pub const DEADLINE: Time = jiff::civil::time(10, 0, 0, 0);

pub fn now() -> jiff::civil::DateTime {
    todo!()
}

pub fn today() -> Date {
    now().date()
}

/// Whole minutes until the deadline; zero or negative once it has passed. Seconds are ignored.
pub fn minutes_to_deadline(_now: Time) -> i64 {
    todo!()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeadlineState {
    /// More than 15 minutes left.
    Ahead { left: u32 },
    /// 1 to 15 minutes left.
    Close { left: u32 },
    Late { by: u32 },
}

impl DeadlineState {
    pub fn at(_now: Time) -> Self {
        todo!()
    }
    /// Short text for the top bar: "faltam 1h20", "10:00 passou há 25 min", "10:00 passou".
    pub fn label(self) -> String {
        todo!()
    }
}

/// Desktop reminders to post the plan, most urgent last.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Reminder {
    ThirtyMinutes,
    TenMinutes,
    Late,
}

/// The reminder to show now, if any. Weekdays only, from 09:30 to 10:30, each at most once
/// (`last` is the latest one shown today). Opening the app at 09:55 shows only `TenMinutes`.
pub fn reminder_due(_now: jiff::civil::DateTime, _last: Option<Reminder>) -> Option<Reminder> {
    todo!()
}

/// "45 min", "2h", "2h30". Zero is "0 min".
pub fn fmt_minutes(_min: u32) -> String {
    todo!()
}

/// "seg., 21 de dez."; adds " de 2025" when the year is not `today`'s.
pub fn fmt_day_short(_date: Date, _today: Date) -> String {
    todo!()
}

/// "segunda-feira, 21 de dezembro"; adds " de 2025" when the year is not `today`'s.
pub fn fmt_day_long(_date: Date, _today: Date) -> String {
    todo!()
}
