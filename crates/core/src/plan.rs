//! The plan as the owner edits it, and its on-disk shape.
//!
//! In memory a work item and its review travel together in one [`Entry`]. The saved file keeps the
//! two parallel arrays (`items`, `review.items`) other tools already read; [`Plan`] converts at that boundary.

use std::sync::atomic::{AtomicU64, Ordering};

use jiff::civil::Date;
use serde::{Deserialize, Serialize};

pub const DEFAULT_GREETING: &str = "Pessoal, bom dia! Segue meu planejamento para hoje, em ordem de prioridade:";
pub const DEFAULT_REVIEW_HEADING: &str = "Revisão do dia:";
pub const DEFAULT_UPDATE_HEADING: &str = "Atualização do plano:";

pub fn default_greeting() -> &'static str {
    crate::i18n::tr(
        DEFAULT_GREETING,
        "Good morning, team! Here's what I'm planning for today, in priority order:",
    )
}

/// Identity of a row while the app runs, so UI state follows a row when it moves. Never saved.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RowId(u64);

impl RowId {
    pub fn fresh() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }

    pub fn as_u64(self) -> u64 {
        self.0
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub title: String,
    pub url: String,
    /// Zero means "not set yet".
    pub timebox_min: u32,
    pub carry_over: bool,
    pub already_done: String,
    pub end_state: String,
    pub validation: String,
    pub risk: String,
}

impl Item {
    /// Nothing typed and no timebox. A blank item is not judged and is not part of the message.
    pub fn is_blank(&self) -> bool {
        let texts = [
            &self.title,
            &self.url,
            &self.already_done,
            &self.end_state,
            &self.validation,
            &self.risk,
        ];
        texts.iter().all(|t| t.trim().is_empty()) && self.timebox_min == 0 && !self.carry_over
    }

    /// Whether the item appears in the plan message, and therefore in what the AI grades.
    pub fn is_posted(&self) -> bool {
        !self.title.trim().is_empty() || !self.end_state.trim().is_empty()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Done,
    Partial,
    NotDone,
    #[default]
    Unset,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Subtask {
    pub id: String,
    pub title: String,
    pub done: bool,
}

impl Subtask {
    pub fn new(title: impl Into<String>) -> Self {
        let now = jiff::Timestamp::now().as_nanosecond();
        Self {
            id: format!("n{now:x}{:x}", RowId::fresh().0),
            title: title.into(),
            done: false,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemReview {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub subtasks: Vec<Subtask>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub progress_note: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub exclude_from_update: bool,
    pub status: Status,
    pub note: String,
    pub next: String,
}

/// One planned item and what became of it.
#[derive(Clone, Debug)]
pub struct Entry {
    pub id: RowId,
    pub item: Item,
    pub review: ItemReview,
    /// The status the item had before it was ticked, so unticking restores it.
    before_done: Status,
}

impl Entry {
    pub fn new(item: Item) -> Self {
        Self::with_review(item, ItemReview::default())
    }

    fn with_review(item: Item, review: ItemReview) -> Self {
        Self {
            id: RowId::fresh(),
            item,
            review,
            before_done: Status::Unset,
        }
    }

    pub fn set_status(&mut self, status: Status) {
        self.before_done = match (status, self.review.status) {
            (Status::Done, Status::Done) => self.before_done,
            (Status::Done, earlier) => earlier,
            _ => Status::Unset,
        };
        self.review.status = status;
    }

    /// The to-do checkbox: it is the review status, not a separate state.
    pub fn set_done(&mut self, done: bool) {
        self.set_status(if done { Status::Done } else { self.before_done });
    }

    pub fn has_title(&self) -> bool {
        !self.item.title.trim().is_empty()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Meeting {
    #[serde(skip, default = "RowId::fresh")]
    pub id: RowId,
    pub name: String,
    pub minutes: u32,
}

impl Meeting {
    pub fn new(name: impl Into<String>, minutes: u32) -> Self {
        Self {
            id: RowId::fresh(),
            name: name.into(),
            minutes,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(from = "PlanFile", into = "PlanFile")]
pub struct Plan {
    pub date: Date,
    pub greeting: String,
    /// `None` until the owner edits it; the default heading applies.
    pub review_heading: Option<String>,
    pub update_heading: Option<String>,
    pub entries: Vec<Entry>,
    pub meetings: Vec<Meeting>,
    pub unplanned: String,
    pub learning: String,
}

/// Something taken out of a plan, held so it can be put back where it was.
#[derive(Clone, Debug)]
#[allow(clippy::large_enum_variant)]
pub enum Removed {
    Entry { index: usize, entry: Entry },
    Meeting { index: usize, meeting: Meeting },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Totals {
    pub work_min: u32,
    pub meeting_min: u32,
}

impl Totals {
    pub fn day(self) -> u32 {
        self.work_min + self.meeting_min
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    pub done: usize,
    pub total: usize,
    pub done_min: u32,
    pub total_min: u32,
}

impl Plan {
    pub fn empty(date: Date) -> Self {
        Self::with_schedule(date, &crate::schedule::Schedule::default())
    }

    pub(crate) fn with_schedule(date: Date, schedule: &crate::schedule::Schedule) -> Self {
        Self {
            date,
            greeting: default_greeting().into(),
            review_heading: None,
            update_heading: None,
            entries: vec![Entry::new(Item::default())],
            meetings: schedule.missing(date, &[]),
            unplanned: String::new(),
            learning: String::new(),
        }
    }

    pub fn review_heading(&self) -> &str {
        self.review_heading
            .as_deref()
            .unwrap_or(crate::i18n::tr(DEFAULT_REVIEW_HEADING, "Daily review:"))
    }

    pub fn update_heading(&self) -> &str {
        self.update_heading
            .as_deref()
            .unwrap_or(crate::i18n::tr(DEFAULT_UPDATE_HEADING, "Plan update:"))
    }

    pub fn entry(&self, id: RowId) -> Option<&Entry> {
        self.entries.iter().find(|e| e.id == id)
    }

    pub fn entry_mut(&mut self, id: RowId) -> Option<&mut Entry> {
        self.entries.iter_mut().find(|e| e.id == id)
    }

    pub fn meeting_mut(&mut self, id: RowId) -> Option<&mut Meeting> {
        self.meetings.iter_mut().find(|m| m.id == id)
    }

    /// Entries with a title, each with its position in the plan.
    pub fn titled(&self) -> impl Iterator<Item = (usize, &Entry)> {
        self.entries.iter().enumerate().filter(|(_, e)| e.has_title())
    }

    pub fn add_item(&mut self, item: Item) -> RowId {
        let entry = Entry::new(item);
        let id = entry.id;
        self.entries.push(entry);
        id
    }

    /// Adds a suggestion from an earlier day, replacing rows the owner never started.
    pub fn add_carry_over(&mut self, title: &str, url: &str) -> RowId {
        self.entries.retain(|e| e.item.is_posted());
        self.add_item(Item {
            title: title.into(),
            url: url.into(),
            carry_over: true,
            ..Item::default()
        })
    }

    pub fn has_title(&self, title: &str) -> bool {
        let wanted = title.trim().to_lowercase();
        self.entries.iter().any(|e| e.item.title.trim().to_lowercase() == wanted)
    }

    /// Moves an entry up (`-1`) or down (`1`). Returns false at the ends of the list.
    pub fn move_entry(&mut self, id: RowId, by: isize) -> bool {
        let Some(from) = self.entries.iter().position(|e| e.id == id) else {
            return false;
        };
        match from.checked_add_signed(by) {
            Some(to) if to < self.entries.len() => {
                let entry = self.entries.remove(from);
                self.entries.insert(to, entry);
                true
            }
            _ => false,
        }
    }

    pub fn remove_entry(&mut self, id: RowId) -> Option<Removed> {
        let index = self.entries.iter().position(|e| e.id == id)?;
        Some(Removed::Entry {
            index,
            entry: self.entries.remove(index),
        })
    }

    pub fn remove_meeting(&mut self, id: RowId) -> Option<Removed> {
        let index = self.meetings.iter().position(|m| m.id == id)?;
        Some(Removed::Meeting {
            index,
            meeting: self.meetings.remove(index),
        })
    }

    pub fn restore(&mut self, removed: Removed) {
        match removed {
            Removed::Entry { index, entry } => self.entries.insert(index.min(self.entries.len()), entry),
            Removed::Meeting { index, meeting } => self.meetings.insert(index.min(self.meetings.len()), meeting),
        }
    }

    pub fn totals(&self) -> Totals {
        Totals {
            work_min: self.entries.iter().map(|e| e.item.timebox_min).sum(),
            meeting_min: self.meetings.iter().map(|m| m.minutes).sum(),
        }
    }

    pub fn progress(&self) -> Progress {
        let mut p = Progress::default();
        for (_, e) in self.titled() {
            p.total += 1;
            p.total_min += e.item.timebox_min;
            if e.review.status == Status::Done {
                p.done += 1;
                p.done_min += e.item.timebox_min;
            }
        }
        p
    }

    /// Changes when anything the AI grades changes. Reviews are not graded.
    pub fn grade_signature(&self) -> String {
        let items: Vec<_> = self.entries.iter().map(|e| &e.item).collect();
        serde_json::json!([self.greeting, items, self.meetings]).to_string()
    }
}

/// The saved file. Field order matters: files stay byte-identical to the ones the web app writes.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PlanFile {
    date: Date,
    greeting: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    review_heading: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    update_heading: Option<String>,
    items: Vec<Item>,
    meetings: Vec<Meeting>,
    review: ReviewFile,
}

#[derive(Serialize, Deserialize)]
struct ReviewFile {
    items: Vec<ItemReview>,
    unplanned: String,
    learning: String,
}

impl From<PlanFile> for Plan {
    fn from(file: PlanFile) -> Self {
        let mut reviews = file.review.items.into_iter();
        Self {
            date: file.date,
            greeting: file.greeting,
            review_heading: file.review_heading,
            update_heading: file.update_heading,
            entries: file
                .items
                .into_iter()
                .map(|item| Entry::with_review(item, reviews.next().unwrap_or_default()))
                .collect(),
            meetings: file.meetings,
            unplanned: file.review.unplanned,
            learning: file.review.learning,
        }
    }
}

impl From<Plan> for PlanFile {
    fn from(plan: Plan) -> Self {
        let (items, reviews) = plan.entries.into_iter().map(|e| (e.item, e.review)).unzip();
        Self {
            date: plan.date,
            greeting: plan.greeting,
            review_heading: plan.review_heading,
            update_heading: plan.update_heading,
            items,
            meetings: plan.meetings,
            review: ReviewFile {
                items: reviews,
                unplanned: plan.unplanned,
                learning: plan.learning,
            },
        }
    }
}
