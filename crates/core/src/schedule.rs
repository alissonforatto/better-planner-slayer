//! Recurring templates seed new plans. Individual dates always own their own meeting rows.
use crate::plan::{Item, Meeting, Plan};
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Template {
    #[serde(default, skip_serializing_if = "Frequency::weekly")]
    pub frequency: Frequency,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub outcome: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub validation: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub url: String,
    pub name: String,
    pub minutes: u32,
    /// Monday through Sunday.
    pub days: [bool; 7],
}

/// Monthly rules count occurrences of a weekday, not calendar rows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Frequency {
    #[default]
    Weekly,
    First,
    Second,
    Third,
    Fourth,
    Fifth,
    Last,
}

impl Frequency {
    fn weekly(&self) -> bool {
        *self == Self::Weekly
    }
    fn matches(self, date: Date) -> bool {
        use Frequency::*;
        match self {
            Weekly => true,
            Last => date.day() + 7 > date.days_in_month(),
            other => [First, Second, Third, Fourth, Fifth][(date.day() as usize - 1) / 7] == other,
        }
    }
    // A last weekday is either its fourth or fifth occurrence.
    fn overlaps(self, other: Self) -> bool {
        use Frequency::*;
        self == other
            || matches!(
                (self, other),
                (Weekly, _) | (_, Weekly) | (Last, Fourth | Fifth) | (Fourth | Fifth, Last)
            )
    }
}

impl Template {
    pub fn occurs(&self, date: Date) -> bool {
        self.days[date.weekday().to_monday_zero_offset() as usize] && self.frequency.matches(date)
    }

    pub fn upcoming(&self, from: Date) -> impl Iterator<Item = Date> + '_ {
        std::iter::successors(Some(from), |d| d.tomorrow().ok())
            .take(366)
            .filter(|&date| self.occurs(date))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Routine {
    Meetings,
    Tasks,
}

impl Routine {
    pub fn initial(self) -> Schedule {
        match self {
            Self::Meetings => Schedule::default(),
            Self::Tasks => Schedule(vec![]),
        }
    }
}

pub const WORKDAYS: [bool; 7] = [true, true, true, true, true, false, false];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Schedule(pub Vec<Template>);

impl Default for Schedule {
    fn default() -> Self {
        Self(vec![Template {
            frequency: Frequency::Weekly,
            name: "Daily".into(),
            minutes: 30,
            days: WORKDAYS,
            outcome: String::new(),
            validation: String::new(),
            url: String::new(),
        }])
    }
}

fn normalized(name: &str) -> String {
    name.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

impl Schedule {
    pub fn validate(&self) -> Result<(), String> {
        for (i, row) in self.0.iter().enumerate() {
            let n = i + 1;
            if row.name.trim().is_empty() {
                return Err(format!("Item {n}: informe o nome."));
            }
            if !(1..=1440).contains(&row.minutes) {
                return Err(format!("Item {n}: use de 1 a 1440 minutos."));
            }
            if !row.days.contains(&true) {
                return Err(format!("Item {n}: escolha pelo menos um dia."));
            }
            let name = normalized(&row.name);
            if self.0[..i].iter().any(|prev| {
                prev.frequency.overlaps(row.frequency)
                    && prev.days.iter().zip(row.days).any(|(a, b)| *a && b)
                    && normalized(&prev.name) == name
            }) {
                return Err(format!("Item {n}: nome repetido no mesmo dia."));
            }
        }
        Ok(())
    }

    pub fn missing_tasks(&self, plan: &Plan) -> Vec<Item> {
        self.0
            .iter()
            .filter(|row| {
                row.occurs(plan.date)
                    && !plan
                        .entries
                        .iter()
                        .any(|entry| normalized(&entry.item.title) == normalized(&row.name))
            })
            .map(|row| Item {
                title: row.name.trim().into(),
                timebox_min: row.minutes,
                end_state: row.outcome.clone(),
                validation: row.validation.clone(),
                url: row.url.clone(),
                ..Item::default()
            })
            .collect()
    }

    pub fn fill_tasks(&self, plan: &mut Plan) {
        let tasks = self.missing_tasks(plan);
        if tasks.is_empty() {
            return;
        }
        if plan.entries.len() == 1 && plan.entries[0].item.is_blank() && plan.entries[0].review == Default::default() {
            plan.entries.clear();
        }
        for item in tasks {
            plan.add_item(item);
        }
    }

    /// A duration edited for this date wins over its recurring default.
    pub fn missing(&self, date: Date, existing: &[Meeting]) -> Vec<Meeting> {
        self.0
            .iter()
            .filter(|r| r.occurs(date) && !existing.iter().any(|m| normalized(&m.name) == normalized(&r.name)))
            .map(|r| Meeting::new(r.name.trim(), r.minutes))
            .collect()
    }
}
