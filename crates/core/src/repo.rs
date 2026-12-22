//! Read-only view of the bot's planning-review repository: ratings, coaching, memory and rubric.

use std::path::{Path, PathBuf};

use jiff::civil::Date;

use crate::settings::Settings;
use crate::store::Store;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Quality {
    Strong,
    Adequate,
    Weak,
    /// Whatever else the report says; may be empty.
    Other(String),
}

#[derive(Clone, Debug)]
pub struct DayReview {
    pub date: Date,
    /// False when the report says no plan was submitted.
    pub submitted: bool,
    /// `None` when the report does not say.
    pub on_time: Option<bool>,
    pub quality: Quality,
    pub coaching: String,
}

#[derive(Clone, Debug, Default)]
pub struct MemoryNote {
    pub description: String,
    pub status: String,
    pub carry_over_count: u32,
    pub next_step: String,
}

#[derive(Clone, Debug, Default)]
pub struct Stats {
    pub plans_expected: Option<u32>,
    pub plans_submitted: Option<u32>,
    pub plans_on_time: Option<u32>,
    pub late_plans: Option<u32>,
    pub reviews_submitted: Option<u32>,
    pub missing_reviews: Option<u32>,
    /// As written by the bot.
    pub average_predictability: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Memory {
    pub date: String,
    pub stats: Stats,
    pub open_items: Vec<MemoryNote>,
    pub coaching: Vec<MemoryNote>,
    pub patterns: Vec<MemoryNote>,
    pub positive: Vec<MemoryNote>,
}

#[derive(Clone, Debug)]
pub struct Posted {
    /// "2026-03-10 09:41", Brasília time.
    pub at: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CarryOver {
    pub title: String,
    pub url: String,
    /// "plano de 2026-03-09" or "memória do bot".
    pub source: String,
    pub note: String,
}

/// The owner as the connected repository tracks them.
#[derive(Clone, Debug)]
pub struct Tracked {
    pub repo: PathBuf,
    pub user_id: String,
    pub name: String,
    pub target_id: String,
    pub channel: String,
    pub other_targets: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Context {
    /// `None` when no repository is connected.
    pub tracked: Option<Tracked>,
    /// Oldest first, at most 20.
    pub reviews: Vec<DayReview>,
    pub memory: Option<Memory>,
    pub last_posted: Option<Posted>,
    pub carry: Vec<CarryOver>,
}

/// Every message is pt-BR text the UI shows as-is.
#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct RepoError(pub String);

/// Blocking. Reads several megabytes of JSON; call it off the UI thread.
pub fn load_context(_settings: &Settings, _store: &Store, _date: Date) -> Result<Context, RepoError> {
    todo!()
}

/// `git pull --ff-only` in the review repository. Blocking, up to 30 seconds.
pub fn pull(_settings: &Settings) -> Result<(), RepoError> {
    todo!()
}

/// The parts of DAY_INSTRUCTIONS.md that define plan quality, plus project-specific instructions.
pub fn rubric(_repo: &Path, _target_id: &str) -> Result<String, RepoError> {
    todo!()
}
