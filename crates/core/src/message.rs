//! A Slack message as data. The clipboard formats and the on-screen preview all come from one [`Message`].

use crate::plan::{Plan, Status};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Span {
    pub text: String,
    /// Absolute http(s) address, already validated.
    pub url: Option<String>,
    pub bold: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Row {
    pub spans: Vec<Span>,
    pub children: Vec<Vec<Span>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    Ordered(Vec<Row>),
    Bulleted(Vec<Row>),
    Paragraphs(Vec<Vec<Span>>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub heading: String,
    pub blocks: Vec<Block>,
    /// Compact messages use `<div>` instead of `<p>`: Slack turns paragraph margins into blank lines before a list.
    pub compact: bool,
}

impl Message {
    /// `text/html` for the clipboard, with the hints Slack reads to keep lists nested.
    pub fn html(&self) -> String {
        todo!()
    }
    /// `text/plain` for the clipboard: what a browser yields when the rendered message is selected and copied.
    /// It must not look like Markdown, or Slack parses it instead of the HTML.
    pub fn plain(&self) -> String {
        todo!()
    }
    /// Slack mrkdwn, for the `.md` copies other tools read.
    pub fn mrkdwn(&self) -> String {
        todo!()
    }
}

/// Splits text into runs, true for the ones inside `backticks` (backticks removed).
pub fn code_runs(_text: &str) -> Vec<(bool, &str)> {
    todo!()
}

pub fn status_label(status: Status) -> &'static str {
    match status {
        Status::Done => "✅ feito",
        Status::Partial => "⏳ parcial",
        Status::NotDone => "❌ não feito",
        Status::Unset => "❔ sem status",
    }
}

pub fn plan_message(_plan: &Plan) -> Message {
    todo!()
}

/// `None` until a status or a closing note gives it content.
pub fn review_message(_plan: &Plan) -> Option<Message> {
    todo!()
}

/// The mid-day update. `None` when no item has something to report.
pub fn progress_message(_plan: &Plan) -> Option<Message> {
    todo!()
}
