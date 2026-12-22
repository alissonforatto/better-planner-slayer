//! The planner without a user interface: the plan model, the rubric checks, the Slack messages,
//! and everything that touches the disk, the review repository or an AI assistant.

pub mod ai;
pub mod checks;
pub mod clock;
pub mod i18n;
pub mod message;
pub mod plan;
mod proc;
pub mod repo;
pub mod schedule;
pub mod settings;
pub mod store;
