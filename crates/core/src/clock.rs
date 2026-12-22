//! Brasília time, the 10:00 deadline and localized formatting.

use jiff::civil::{Date, Time, Weekday};

pub const TZ: &str = "America/Sao_Paulo";
pub const DEADLINE: Time = jiff::civil::time(10, 0, 0, 0);

pub fn now() -> jiff::civil::DateTime {
    let zone = jiff::tz::TimeZone::get(TZ).expect("the time zone database is bundled");
    jiff::Timestamp::now().to_zoned(zone).datetime()
}

pub fn today() -> Date {
    now().date()
}

/// Whole minutes until the deadline; zero or negative once it has passed. Seconds are ignored.
pub fn minutes_to_deadline(now: Time) -> i64 {
    minute_of_day(DEADLINE) - minute_of_day(now)
}

fn minute_of_day(time: Time) -> i64 {
    i64::from(time.hour()) * 60 + i64::from(time.minute())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeadlineState {
    /// More than 15 minutes left.
    Ahead {
        left: u32,
    },
    /// 1 to 15 minutes left.
    Close {
        left: u32,
    },
    Late {
        by: u32,
    },
}

impl DeadlineState {
    pub fn at(now: Time) -> Self {
        let left = minutes_to_deadline(now);
        let abs = left.unsigned_abs() as u32;
        match left {
            16.. => Self::Ahead { left: abs },
            1..=15 => Self::Close { left: abs },
            _ => Self::Late { by: abs },
        }
    }
    /// Short text for the top bar: "faltam 1h20", "10:00 passou há 25 min", "10:00 passou".
    pub fn label(self) -> String {
        match self {
            Self::Ahead { left } | Self::Close { left } => crate::trf!("faltam {}", "{} left", fmt_minutes(left)),
            Self::Late { by: 0 | 120.. } => crate::i18n::tr("10:00 passou", "10:00 has passed").into(),
            Self::Late { by } => crate::trf!("10:00 passou há {}", "10:00 passed {} ago", fmt_minutes(by)),
        }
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
pub fn reminder_due(now: jiff::civil::DateTime, last: Option<Reminder>) -> Option<Reminder> {
    if matches!(now.date().weekday(), Weekday::Saturday | Weekday::Sunday) {
        return None;
    }
    let due = match -minutes_to_deadline(now.time()) {
        -30..=-11 => Reminder::ThirtyMinutes,
        -10..=-1 => Reminder::TenMinutes,
        0..=30 => Reminder::Late,
        _ => return None,
    };
    last.is_none_or(|shown| due > shown).then_some(due)
}

/// "45 min", "2h", "2h30". Zero is "0 min".
pub fn fmt_minutes(min: u32) -> String {
    match (min / 60, min % 60) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h}h"),
        (h, m) => crate::trf!("{h}h{m:02}", "{h}h {m} min"),
    }
}

/// "seg., 21 de dez."; adds " de 2025" when the year is not `today`'s.
pub fn fmt_day_short(date: Date, today: Date) -> String {
    fmt_day(date, today, false)
}

/// "segunda-feira, 21 de dezembro"; adds " de 2025" when the year is not `today`'s.
pub fn fmt_day_long(date: Date, today: Date) -> String {
    fmt_day(date, today, true)
}

fn fmt_day(date: Date, today: Date, long: bool) -> String {
    use crate::i18n::{Language, language};

    let locale = language();
    let (weekdays, months) = match locale {
        Language::Pt => (&WEEKDAYS, &MONTHS),
        Language::En => (&WEEKDAYS_EN, &MONTHS_EN),
    };
    let select = |(short, full): (&'static str, &'static str)| if long { full } else { short };
    let weekday = select(weekdays[weekday_index(date)]);
    let month = select(months[month_index(date)]);
    let day = date.day();
    let year = date.year();
    match (locale, year == today.year()) {
        (Language::Pt, true) => format!("{weekday}, {day} de {month}"),
        (Language::Pt, false) => format!("{weekday}, {day} de {month} de {year}"),
        (Language::En, true) => format!("{weekday}, {month} {day}"),
        (Language::En, false) => format!("{weekday}, {month} {day}, {year}"),
    }
}

const WEEKDAYS_EN: [(&str, &str); 7] = [
    ("Mon", "Monday"),
    ("Tue", "Tuesday"),
    ("Wed", "Wednesday"),
    ("Thu", "Thursday"),
    ("Fri", "Friday"),
    ("Sat", "Saturday"),
    ("Sun", "Sunday"),
];

const MONTHS_EN: [(&str, &str); 12] = [
    ("Jan", "January"),
    ("Feb", "February"),
    ("Mar", "March"),
    ("Apr", "April"),
    ("May", "May"),
    ("Jun", "June"),
    ("Jul", "July"),
    ("Aug", "August"),
    ("Sep", "September"),
    ("Oct", "October"),
    ("Nov", "November"),
    ("Dec", "December"),
];

/// Short and long forms, Monday first.
const WEEKDAYS: [(&str, &str); 7] = [
    ("seg.", "segunda-feira"),
    ("ter.", "terça-feira"),
    ("qua.", "quarta-feira"),
    ("qui.", "quinta-feira"),
    ("sex.", "sexta-feira"),
    ("sáb.", "sábado"),
    ("dom.", "domingo"),
];

const MONTHS: [(&str, &str); 12] = [
    ("jan.", "janeiro"),
    ("fev.", "fevereiro"),
    ("mar.", "março"),
    ("abr.", "abril"),
    ("mai.", "maio"),
    ("jun.", "junho"),
    ("jul.", "julho"),
    ("ago.", "agosto"),
    ("set.", "setembro"),
    ("out.", "outubro"),
    ("nov.", "novembro"),
    ("dez.", "dezembro"),
];

fn weekday_index(date: Date) -> usize {
    date.weekday().to_monday_zero_offset() as usize
}

fn month_index(date: Date) -> usize {
    date.month() as usize - 1
}
