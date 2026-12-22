//! Optional AI draft and grade, through an installed CLI assistant or the Anthropic API. Every call blocks.

use serde::Deserialize;

use crate::plan::{Item, Meeting, Plan, RowId};
use crate::repo::Context;
use crate::settings::Provider;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Detected {
    Missing,
    /// Installed; only a connection test can confirm the login.
    Installed,
    SignedIn,
    NeedsLogin,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GradeQuality {
    Strong,
    Adequate,
    Weak,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GradeNote {
    pub ok: bool,
    pub issues: Vec<String>,
    pub suggestion: String,
}

/// A grade belongs to the plan it was run on: compare `signature` with [`Plan::grade_signature`] to see if it is stale.
#[derive(Clone, Debug)]
pub struct Grade {
    pub quality: GradeQuality,
    pub summary: String,
    pub coaching: String,
    pub notes: Vec<(RowId, GradeNote)>,
    pub signature: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Draft {
    pub greeting: String,
    pub items: Vec<Item>,
    pub meetings: Vec<Meeting>,
    pub changes: Vec<String>,
    pub questions: Vec<String>,
}

impl Draft {
    /// Replaces greeting, items and meetings. An empty greeting or item list keeps the current one.
    pub fn apply_to(&self, _plan: &mut Plan) {
        todo!()
    }
}

/// Every message is pt-BR text the UI shows as-is.
#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct AiError(pub String);

/// Looks for the three CLIs in parallel, in the order of [`Provider::CLIS`].
pub fn detect() -> [Detected; 3] {
    todo!()
}

/// Sends a fixed prompt with no planning data.
pub fn test(_provider: Provider) -> Result<(), AiError> {
    todo!()
}

pub fn grade(_provider: Provider, _context: Option<&Context>, _plan: &Plan) -> Result<Grade, AiError> {
    todo!()
}

pub fn draft(_provider: Provider, _context: Option<&Context>, _plan: &Plan, _notes: &str) -> Result<Draft, AiError> {
    todo!()
}
