//! What the workspace fetches or sends out: the review repository, the AI assistant, the clipboard and reminders.

use planner_core::i18n::tr;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::{AppContext as _, Context, SharedString, SystemNotification};
use planner_core::clock::{self, Reminder, fmt_minutes, minutes_to_deadline, reminder_due};
use planner_core::message::{Message, plan_message, progress_message, review_message};
use planner_core::plan::{Plan, RowId};
use planner_core::repo::{self, Context as RepoContext};
use planner_core::settings::Provider;
use planner_core::{ai, clock::DeadlineState};

use crate::clipboard::copy_message;
use crate::workspace::{Tab, Workspace};

pub const REMINDER_TAG: &str = "plannerslayer-deadline";
const COPIED_FOR: Duration = Duration::from_millis(2500);

#[derive(Default)]
pub struct ContextState {
    pub value: Option<Rc<RepoContext>>,
    pub error: Option<SharedString>,
    request: u64,
    pub refreshing: bool,
    pub refreshed_at: Option<SharedString>,
    pub refresh_error: Option<SharedString>,
}

#[derive(Default)]
pub struct GradeState {
    pub improving: bool,
    pub proposal: Option<ai::Proposal>,
    pub improvement_error: Option<SharedString>,
    pub applied: bool,
    pub result: Option<Rc<ai::Grade>>,
    issues: HashMap<RowId, usize>,
    pub busy: bool,
    pub error: Option<SharedString>,
}

impl GradeState {
    fn set_result(&mut self, grade: ai::Grade) {
        self.issues = grade
            .notes
            .iter()
            .enumerate()
            .filter(|(_, (_, note))| !note.ok)
            .map(|(index, (id, _))| (*id, index))
            .collect();
        self.result = Some(Rc::new(grade));
    }

    pub fn issue(&self, id: RowId) -> Option<&ai::GradeNote> {
        let index = *self.issues.get(&id)?;
        Some(&self.result.as_ref()?.notes[index].1)
    }
}

#[derive(Default)]
pub struct DraftState {
    pub busy: bool,
    pub error: Option<SharedString>,
    pub changes: Vec<SharedString>,
    pub questions: Vec<SharedString>,
    /// The plan as it was before the draft replaced it.
    pub backup: Option<Box<Plan>>,
}

impl Workspace {
    pub fn load_context(&mut self, cx: &mut Context<Self>) {
        self.context.request += 1;
        let request = self.context.request;
        self.context.error = None;
        self.context.refreshing = false;
        self.context.refresh_error = None;
        let (settings, store, date) = (self.settings.clone(), self.store.clone(), self.doc.read(cx).date());
        let task = cx.background_spawn(async move { repo::load_context(&settings, &store, date) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                if this.context.request != request {
                    return;
                }
                match result {
                    Ok(context) => this.context.value = Some(Rc::new(context)),
                    Err(error) => this.context.error = Some(error.to_string().into()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// `git pull`, then read again. A failure keeps what was shown and the time of the last success.
    pub fn refresh_history(&mut self, cx: &mut Context<Self>) {
        self.context.request += 1;
        let request = self.context.request;
        self.context.refreshing = true;
        self.context.refresh_error = None;
        let (settings, store, date) = (self.settings.clone(), self.store.clone(), self.doc.read(cx).date());
        let task = cx.background_spawn(async move {
            repo::pull(&settings)?;
            repo::load_context(&settings, &store, date)
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                if this.context.request != request {
                    return;
                }
                this.context.refreshing = false;
                match result {
                    Ok(context) => {
                        this.context.value = Some(Rc::new(context));
                        this.context.error = None;
                        let now = clock::now().time();
                        this.context.refreshed_at = Some(format!("{:02}:{:02}:{:02}", now.hour(), now.minute(), now.second()).into());
                    }
                    Err(error) => this.context.refresh_error = Some(error.to_string().into()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    pub fn ai_enabled(&self) -> bool {
        self.settings.provider != Provider::None
    }

    pub fn improve_plan(&mut self, cx: &mut Context<Self>) {
        if !self.ai_enabled() || self.grade.improving || self.draft.busy {
            return;
        }
        let Some(plan) = self.doc.read(cx).plan().cloned() else { return };
        let (provider, context, day) = (self.settings.provider, self.context.value.as_deref().cloned(), self.day_seq);
        self.grade.improving = true;
        self.grade.improvement_error = None;
        self.grade.proposal = None;
        self.grade.applied = false;
        let task = cx.background_spawn(async move { ai::improve(provider, context.as_ref(), &plan) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                if this.day_seq != day {
                    return;
                }
                this.grade.improving = false;
                match result {
                    Ok(patch) => this.grade.proposal = Some(patch),
                    Err(error) => this.grade.improvement_error = Some(error.to_string().into()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    pub fn apply_improvement(&mut self, cx: &mut Context<Self>) {
        let Some(mut plan) = self.doc.read(cx).plan().cloned() else {
            return;
        };
        let Some(patch) = &mut self.grade.proposal else { return };
        if !patch.swap(&mut plan) {
            return;
        }
        self.doc.update(cx, |doc, cx| doc.replace(plan, cx));
        self.grade.applied = !self.grade.applied;
        cx.notify();
    }

    pub fn run_grade(&mut self, cx: &mut Context<Self>) {
        let Some(plan) = self.doc.read(cx).plan().cloned() else { return };
        let (provider, context, day) = (self.settings.provider, self.context.value.as_deref().cloned(), self.day_seq);
        self.grade.busy = true;
        self.grade.error = None;
        let task = cx.background_spawn(async move { ai::grade(provider, context.as_ref(), &plan) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                if this.day_seq != day {
                    return;
                }
                this.grade.busy = false;
                match result {
                    Ok(grade) => this.grade.set_result(grade),
                    Err(error) => this.grade.error = Some(error.to_string().into()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    pub fn run_draft(&mut self, cx: &mut Context<Self>) {
        let Some(plan) = self.doc.read(cx).plan().cloned() else { return };
        let notes = self.plan.read(cx).notes_text(cx);
        let (provider, context, day) = (self.settings.provider, self.context.value.as_deref().cloned(), self.day_seq);
        self.draft.busy = true;
        self.draft.error = None;
        let task = cx.background_spawn(async move { ai::draft(provider, context.as_ref(), &plan, &notes) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                if this.day_seq != day {
                    return;
                }
                this.draft.busy = false;
                match result {
                    Ok(draft) => this.apply_draft(&draft, cx),
                    Err(error) => this.draft.error = Some(error.to_string().into()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn apply_draft(&mut self, draft: &ai::Draft, cx: &mut Context<Self>) {
        // The plan as it is now, so what was typed while the assistant worked comes back with the undo.
        let Some(current) = self.doc.read(cx).plan().cloned() else { return };
        let mut drafted = current.clone();
        draft.apply_to(&mut drafted);
        self.draft.backup = Some(Box::new(current));
        self.draft.changes = draft.changes.iter().map(|c| c.clone().into()).collect();
        self.draft.questions = draft.questions.iter().map(|q| q.clone().into()).collect();
        self.doc.update(cx, |doc, cx| doc.replace(drafted, cx));
    }

    pub fn undo_draft(&mut self, cx: &mut Context<Self>) {
        let Some(backup) = self.draft.backup.take() else { return };
        self.draft.changes.clear();
        self.draft.questions.clear();
        self.doc.update(cx, |doc, cx| doc.replace(*backup, cx));
        cx.notify();
    }

    /// The message the current tab's Copy button sends, if it has one.
    pub fn current_message(&self, cx: &gpui_kit::App) -> Option<Message> {
        let plan = self.doc.read(cx).plan()?;
        match self.tab {
            Tab::Plan => Some(plan_message(plan)),
            Tab::Todo => progress_message(plan),
            Tab::Review => review_message(plan),
            Tab::History => None,
        }
    }

    pub fn copy_current(&mut self, cx: &mut Context<Self>) {
        let Some(message) = self.current_message(cx) else { return };
        let copied = copy_message(&message, cx);
        if let Err(error) = &copied {
            eprintln!("plannerslayer: falha ao copiar: {error:#}");
        }
        if copied.is_ok() && self.tab == Tab::Plan && self.is_today(cx) {
            self.app_state.copied_on = Some(self.clock.date());
            self.save_state();
        }
        let clear = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(COPIED_FOR).await;
            this.update(cx, |this, cx| {
                this.copy_feedback = None;
                cx.notify();
            })
            .ok();
        });
        self.copy_feedback = Some((copied.is_ok(), clear));
        cx.notify();
    }

    /// Shows the desktop reminder that is due, while today's plan has not been copied.
    pub fn remind(&mut self, cx: &mut Context<Self>) {
        if self.copied_today() {
            return;
        }
        let today = self.clock.date();
        let last = self.reminder.filter(|(day, _)| *day == today).map(|(_, reminder)| reminder);
        let Some(due) = reminder_due(self.clock, last) else { return };
        self.reminder = Some((today, due));
        let left = fmt_minutes(minutes_to_deadline(self.clock.time()).unsigned_abs() as u32);
        let body = match due {
            Reminder::ThirtyMinutes => planner_core::trf!(
                "Faltam {left} para as 10:00. Poste primeiro, refine depois na thread.",
                "{left} until 10 a.m. Post first and refine it in the thread."
            ),
            Reminder::TenMinutes => planner_core::trf!(
                "Faltam {left} para as 10:00. Poste o que está pronto agora e refine na thread.",
                "{left} until 10 a.m. Post what's ready now and refine it in the thread."
            ),
            Reminder::Late => tr(
                "Passou das 10:00. Um plano atrasado ainda vale mais que nenhum: poste agora.",
                "It's past 10 a.m. A late plan still helps. Post it now.",
            )
            .into(),
        };
        cx.show_system_notification(SystemNotification {
            tag: REMINDER_TAG.into(),
            title: "PLANNERSLAYER".into(),
            body: body.into(),
            actions: Vec::new(),
        });
    }

    /// Carries the countdown on a workday morning until the plan is copied.
    pub fn window_title(&self) -> String {
        use jiff::civil::Weekday::{Saturday, Sunday};
        let workday = !matches!(self.clock.date().weekday(), Saturday | Sunday);
        let morning = (5..12).contains(&self.clock.time().hour());
        if workday && morning && !self.copied_today() {
            format!("PLANNERSLAYER · {}", DeadlineState::at(self.clock.time()).label())
        } else {
            "PLANNERSLAYER".into()
        }
    }
}
