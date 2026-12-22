//! Deterministic checks that mirror the "strong" criteria in the bot's rubric.

use crate::plan::{Entry, Item, Plan, RowId};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Warn,
    Error,
}

/// The input that fixes a check, so the UI can show the problem under it and jump to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Field {
    Greeting,
    Title,
    Url,
    Timebox,
    EndState,
    Validation,
    Risk,
    Status,
    Note,
    Next,
    Learning,
}

/// One unmet criterion. Meeting every criterion is an empty list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Check {
    pub severity: Severity,
    pub text: String,
    pub field: Option<Field>,
    pub entry: Option<RowId>,
}

/// Everything between a plan and "ready to paste".
#[derive(Clone, Debug, Default)]
pub struct Pending {
    pub general: Vec<Check>,
    pub items: Vec<(RowId, Vec<Check>)>,
}

impl Pending {
    /// General checks plus failing items (an item counts once).
    pub fn count(&self) -> usize {
        self.general.len() + self.items.len()
    }
    pub fn worst(&self) -> Option<Severity> {
        self.general.iter().chain(self.items.iter().flat_map(|(_, c)| c)).map(|c| c.severity).max()
    }
    pub fn of(&self, id: RowId) -> &[Check] {
        self.items.iter().find(|(e, _)| *e == id).map_or(&[], |(_, c)| c)
    }
}

/// Blank items yield nothing: no verdict until the owner starts.
pub fn check_item(_entry: &Entry) -> Vec<Check> {
    let _: Option<&Item> = None;
    todo!()
}

pub fn check_plan(_plan: &Plan) -> Pending {
    todo!()
}

pub fn check_review(_plan: &Plan) -> Vec<Check> {
    todo!()
}
