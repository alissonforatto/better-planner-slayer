//! A Slack message as data. The clipboard formats and the on-screen preview all come from one [`Message`].

use std::sync::LazyLock;

use regex::Regex;

use crate::clock::fmt_minutes;
use crate::plan::{Entry, Plan, Status};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Span {
    pub text: String,
    /// Absolute http(s) address, already validated.
    pub url: Option<String>,
    /// The address exactly as typed. Only mrkdwn uses it: the `.md` copies keep what was written, valid or not.
    pub typed_url: Option<String>,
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
        let tag = if self.compact { "div" } else { "p" };
        let paragraph = |spans: &[Span]| format!("<{tag}>{}</{tag}>", inline_html(spans));
        let mut out = String::new();
        if !self.heading.is_empty() {
            out += &paragraph(&[Span::text(&self.heading)]);
        }
        for block in &self.blocks {
            match block {
                Block::Ordered(rows) => out += &list_html(true, rows),
                Block::Bulleted(rows) => out += &list_html(false, rows),
                Block::Paragraphs(rows) => rows.iter().for_each(|r| out += &paragraph(r)),
            }
        }
        out
    }

    /// `text/plain` for the clipboard: what a browser yields when the rendered message is selected and copied.
    /// It must not look like Markdown, or Slack parses it instead of the HTML.
    pub fn plain(&self) -> String {
        let mut out = String::new();
        let mut gap = "";
        // A browser leaves a blank line after a `<p>`, and none after a `<div>` or a list item.
        let after_paragraph = if self.compact { "\n" } else { "\n\n" };
        let mut push = |spans: &[Span], after: &'static str| {
            let text = plain_text(spans);
            if !text.is_empty() {
                out += gap;
                out += &text;
                gap = after;
            }
        };
        push(&[Span::text(&self.heading)], after_paragraph);
        for block in &self.blocks {
            match block {
                Block::Ordered(rows) | Block::Bulleted(rows) => {
                    for row in rows {
                        push(&row.spans, "\n");
                        row.children.iter().for_each(|child| push(child, "\n"));
                    }
                }
                Block::Paragraphs(rows) => rows.iter().for_each(|row| push(row, after_paragraph)),
            }
        }
        out
    }

    /// Slack mrkdwn, for the `.md` copies other tools read.
    pub fn mrkdwn(&self) -> String {
        let mut lines = Vec::new();
        if !self.heading.is_empty() {
            lines.push(self.heading.clone());
            // Only the review (paragraph margins, no bullets) has no blank line under its heading.
            if self.compact || self.blocks.iter().any(|b| matches!(b, Block::Bulleted(_))) {
                lines.push(String::new());
            }
        }
        for block in &self.blocks {
            let (rows, ordered) = match block {
                Block::Paragraphs(rows) => {
                    lines.extend(rows.iter().map(|r| inline_mrkdwn(r)));
                    continue;
                }
                Block::Ordered(rows) => (rows, true),
                Block::Bulleted(rows) => (rows, false),
            };
            for (i, row) in rows.iter().enumerate() {
                let marker = if ordered { format!("{}.", i + 1) } else { "•".into() };
                lines.push(format!("{marker} {}", inline_mrkdwn(&row.spans)));
                lines.extend(row.children.iter().map(|c| format!("    • {}", inline_mrkdwn(c))));
            }
            // Slack needs a blank line to end the nested task list before Reuniões.
            if ordered {
                lines.push(String::new());
            }
        }
        format!("{}\n", lines.join("\n").trim())
    }
}

impl Span {
    fn text(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }

    fn bold(text: impl Into<String>) -> Self {
        Self {
            bold: true,
            ..Self::text(text)
        }
    }

    /// `typed` is a trimmed address as the owner wrote it, possibly empty.
    fn link(text: impl Into<String>, typed: &str) -> Self {
        Self {
            url: task_link(typed),
            typed_url: (!typed.is_empty()).then(|| typed.to_string()),
            ..Self::text(text)
        }
    }
}

/// Adds `https://` when the scheme is missing; `None` when the result is still not an address.
fn task_link(typed: &str) -> Option<String> {
    if typed.is_empty() {
        return None;
    }
    let lower = typed.to_ascii_lowercase();
    let href = if lower.starts_with("http://") || lower.starts_with("https://") {
        typed.to_string()
    } else {
        format!("https://{typed}")
    };
    url::Url::parse(&href).is_ok().then_some(href)
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn inline_html(spans: &[Span]) -> String {
    spans
        .iter()
        .map(|span| {
            let mut html: String = code_runs(&span.text)
                .into_iter()
                .map(|(code, run)| {
                    let run = escape(run).replace("\r\n", "<br>").replace(['\r', '\n'], "<br>");
                    if code { format!("<code>{run}</code>") } else { run }
                })
                .collect();
            if span.bold {
                html = format!("<b>{html}</b>");
            }
            match &span.url {
                Some(url) => {
                    let href = escape(url);
                    format!("<a href=\"{href}\" data-stringify-link=\"{href}\">{html}</a>")
                }
                None => html,
            }
        })
        .collect()
}

fn list_html(ordered: bool, rows: &[Row]) -> String {
    let items = rows.iter().map(|row| {
        let children = row.children.iter().map(|c| inline_html(c)).collect::<Vec<_>>();
        let nested = if children.is_empty() {
            String::new()
        } else {
            list_element(false, &children, 1)
        };
        format!("{}{nested}", inline_html(&row.spans))
    });
    list_element(ordered, &items.collect::<Vec<_>>(), 0)
}

fn list_element(ordered: bool, items: &[String], depth: usize) -> String {
    let (tag, kind) = if ordered {
        ("ol", "ordered-list")
    } else {
        ("ul", "unordered-list")
    };
    let items: String = items
        .iter()
        .map(|item| format!("<li data-stringify-indent=\"{depth}\" data-stringify-border=\"0\">{item}</li>"))
        .collect();
    format!("<{tag} data-stringify-type=\"{kind}\" data-list-tree=\"true\" data-indent=\"{depth}\" data-border=\"0\">{items}</{tag}>")
}

/// One element's text with HTML whitespace collapsing: each line keeps single spaces and no leading or trailing ones.
fn plain_text(spans: &[Span]) -> String {
    let text: String = spans.iter().flat_map(|s| code_runs(&s.text)).map(|(_, run)| run).collect();
    let lines: Vec<String> = text
        .replace("\r\n", "\n")
        .split(['\r', '\n'])
        .map(|line| {
            line.split([' ', '\t', '\x0c'])
                .filter(|w| !w.is_empty())
                .collect::<Vec<_>>()
                .join(" ")
                .replace('\u{a0}', " ")
        })
        .collect();
    lines.join("\n")
}

fn inline_mrkdwn(spans: &[Span]) -> String {
    spans
        .iter()
        .map(|span| match span.typed_url.as_ref().or(span.url.as_ref()) {
            Some(url) => format!("<{url}|{}>", span.text),
            None if span.bold => format!("*{}* ", span.text.trim()),
            None => span.text.clone(),
        })
        .collect()
}

/// Splits text into runs, true for the ones inside `backticks` (backticks removed).
pub fn code_runs(text: &str) -> Vec<(bool, &str)> {
    static CODE: LazyLock<Regex> = LazyLock::new(|| Regex::new("`([^`\r\n]+)`").expect("valid pattern"));
    let mut runs = Vec::new();
    let mut plain_from = 0;
    for found in CODE.captures_iter(text) {
        let (whole, inner) = (found.get_match(), found.get(1).expect("the group always matches"));
        runs.push((false, &text[plain_from..whole.start()]));
        runs.push((true, inner.as_str()));
        plain_from = whole.end();
    }
    runs.push((false, &text[plain_from..]));
    runs.retain(|(_, run)| !run.is_empty());
    runs
}

pub fn status_label(status: Status) -> &'static str {
    match status {
        Status::Done => crate::i18n::tr("✅ feito", "✅ done"),
        Status::Partial => crate::i18n::tr("⏳ parcial", "⏳ partial"),
        Status::NotDone => crate::i18n::tr("❌ não feito", "❌ not done"),
        Status::Unset => crate::i18n::tr("❔ sem status", "❔ no status"),
    }
}

pub fn plan_message(plan: &Plan) -> Message {
    let rows: Vec<Row> = plan.entries.iter().filter(|e| e.item.is_posted()).map(plan_row).collect();
    let mut blocks = Vec::new();
    if !rows.is_empty() {
        blocks.push(Block::Ordered(rows));
    }
    let meetings: Vec<_> = plan.meetings.iter().filter(|m| !m.name.trim().is_empty()).collect();
    if !meetings.is_empty() {
        let total = meetings.iter().map(|m| m.minutes).sum();
        blocks.push(Block::Paragraphs(vec![vec![Span::text(crate::trf!(
            "Reuniões ({} no total):",
            "Meetings ({} total):",
            fmt_minutes(total)
        ))]]));
        let bullets = meetings.iter().map(|m| {
            let time = if m.minutes == 0 {
                String::new()
            } else {
                format!(": {}", fmt_minutes(m.minutes))
            };
            Row {
                spans: vec![Span::text(format!("{}{time}", m.name.trim()))],
                children: Vec::new(),
            }
        });
        blocks.push(Block::Bulleted(bullets.collect()));
    }
    Message {
        heading: plan.greeting.trim().into(),
        blocks,
        compact: true,
    }
}

fn plan_row(entry: &Entry) -> Row {
    let item = &entry.item;
    let (title, url) = (item.title.trim(), item.url.trim());
    let mut spans = vec![Span::link(if title.is_empty() { url } else { title }, url)];
    if item.timebox_min > 0 {
        spans.push(Span::text(format!(" | timebox: {}", fmt_minutes(item.timebox_min))));
    }
    let already_done = if item.carry_over { item.already_done.as_str() } else { "" };
    let children = [
        (crate::i18n::tr("Já feito: ", "Already done: "), already_done),
        (crate::i18n::tr("Fim do dia: ", "End of day: "), &item.end_state),
        (crate::i18n::tr("Validação: ", "Validation: "), &item.validation),
        (crate::i18n::tr("Dependência/risco: ", "Dependency/risk: "), &item.risk),
    ]
    .into_iter()
    .filter(|(_, value)| !value.trim().is_empty())
    .map(|(label, value)| vec![Span::bold(label), Span::text(value.trim())])
    .collect();
    Row { spans, children }
}

fn headline(entry: &Entry) -> Span {
    Span::link(entry.item.title.trim(), entry.item.url.trim())
}

/// `None` until a status or a closing note gives it content.
pub fn review_message(plan: &Plan) -> Option<Message> {
    // A "sem status" line is never pasted into Slack; `check_review` flags it instead.
    let rows: Vec<Row> = plan
        .titled()
        .filter(|(_, e)| e.review.status != Status::Unset)
        .map(|(_, e)| {
            let (note, next) = (e.review.note.trim(), e.review.next.trim());
            let dash = if note.is_empty() { String::new() } else { format!(" — {note}") };
            let mut spans = vec![headline(e), Span::text(format!(": {}{dash}", status_label(e.review.status)))];
            if e.review.status != Status::Done && !next.is_empty() {
                spans.push(Span::text(crate::trf!(" Próximo passo: {next}", " Next step: {next}")));
            }
            Row {
                spans,
                children: Vec::new(),
            }
        })
        .collect();
    let mut blocks = Vec::new();
    if !rows.is_empty() {
        blocks.push(Block::Ordered(rows));
    }
    let tail: Vec<Vec<Span>> = [
        (crate::i18n::tr("Não planejado: ", "Unplanned: "), &plan.unplanned),
        (crate::i18n::tr("Aprendizado: ", "Lesson learned: "), &plan.learning),
    ]
    .into_iter()
    .filter(|(_, value)| !value.trim().is_empty())
    .map(|(label, value)| vec![Span::bold(label), Span::text(value.trim())])
    .collect();
    if !tail.is_empty() {
        blocks.push(Block::Paragraphs(tail));
    }
    (!blocks.is_empty()).then(|| Message {
        heading: plan.review_heading().trim().into(),
        blocks,
        compact: false,
    })
}

/// The mid-day update. `None` when no item has something to report.
pub fn progress_message(plan: &Plan) -> Option<Message> {
    let rows: Vec<Row> = plan
        .titled()
        .filter(|(_, e)| !e.review.exclude_from_update)
        .filter_map(|(_, e)| {
            let note = e.review.progress_note.trim();
            let tasks: Vec<_> = e.review.subtasks.iter().filter(|t| !t.title.trim().is_empty()).collect();
            if note.is_empty() && tasks.is_empty() && e.review.status == Status::Unset {
                return None;
            }
            let mut spans = vec![headline(e)];
            if e.review.status != Status::Unset {
                spans.push(Span::text(format!(": {}", status_label(e.review.status))));
            }
            if !note.is_empty() {
                spans.push(Span::text(format!(" — {note}")));
            }
            let children = tasks
                .iter()
                .map(|t| vec![Span::text(format!("{} {}", if t.done { "✅" } else { "◻️" }, t.title.trim()))]);
            Some(Row {
                spans,
                children: children.collect(),
            })
        })
        .collect();
    (!rows.is_empty()).then(|| Message {
        heading: plan.update_heading().trim().into(),
        blocks: vec![Block::Bulleted(rows)],
        compact: false,
    })
}
