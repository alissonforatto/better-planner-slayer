//! The morning plan tab: the items, carry-overs, meetings and the AI draft.

use planner_core::i18n::{Language, language, tr};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gpui_kit::component::ElementExt as _;
use gpui_kit::component::input::{InputMode, TextareaMode};
use gpui_kit::prelude::*;
use gpui_kit::{App, Bounds, Context, Entity, Pixels, ScrollHandle, Subscription, WeakEntity, Window, div, point, px};
use planner_core::checks;
use planner_core::plan::{Item, Plan, RowId};

use crate::document::{Document, DocumentEvent};
use crate::fields::{Field, area, line};
use crate::item_editor::ItemEditor;
use crate::panels::reveal;
use crate::widgets::{Panes, panes};
use crate::workspace::Workspace;

/// Where rows were last drawn, for scrolling one into view.
type Placed = Rc<RefCell<HashMap<Target, Bounds<Pixels>>>>;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Target {
    Item(RowId),
    Greeting,
}

pub struct MeetingRow {
    pub id: RowId,
    pub name: Field<InputMode>,
    pub minutes: Field<InputMode>,
}

fn greeting_placeholder() -> &'static str {
    tr("Escreva uma abertura…", "Write an opening…")
}
fn notes_placeholder() -> &'static str {
    tr(
        "Escreva solto o que vai fazer hoje: tickets, reuniões, o que ficou de ontem, bloqueios… A IA monta (ou melhora) o plano no formato que o bot avalia como strong.",
        "Jot down what you'll do today: tickets, meetings, leftovers from yesterday, blockers… AI drafts or improves your plan using the format the bot scores as strong.",
    )
}

pub struct PlanView {
    language: Language,
    pub task_schedule: Entity<crate::schedule::Editor>,
    pub bot_check: bool,
    pub schedule: Entity<crate::schedule::Editor>,
    pub doc: Entity<Document>,
    pub workspace: WeakEntity<Workspace>,
    pub rows: Vec<Entity<ItemEditor>>,
    pub meetings: Vec<MeetingRow>,
    pub greeting: Field<TextareaMode>,
    pub notes: Field<TextareaMode>,
    /// `None` until the owner opens or closes it; then it opens when there is something in it.
    pub draft_open: Option<bool>,
    pub coaching_open: bool,
    pub mrkdwn_open: bool,
    pub posted_open: bool,
    scroll: ScrollHandle,
    aside_scroll: ScrollHandle,
    pub placed: Placed,
    _subscriptions: Vec<Subscription>,
}

impl PlanView {
    pub fn new(doc: Entity<Document>, workspace: WeakEntity<Workspace>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let greeting_state = area("", greeting_placeholder(), (1, 6), window, cx);
        let greeting = Field::bind(greeting_state, &doc, window, cx, |plan, text| plan.greeting = text);
        let notes_state = area("", notes_placeholder(), (3, 12), window, cx);
        let notes = Field::watch(notes_state, window, cx, |_: &mut Self, _, _, cx| cx.notify());
        let subscriptions = vec![cx.subscribe_in(&doc, window, |this, _, event, window, cx| match event {
            DocumentEvent::Edited => this.sync(window, cx),
            DocumentEvent::Replaced => this.rebuild(window, cx),
        })];
        let mut this = Self {
            language: language(),
            bot_check: false,
            task_schedule: cx.new(|cx| crate::schedule::Editor::tasks(doc.clone(), cx)),
            schedule: cx.new(|cx| crate::schedule::Editor::new(doc.clone(), cx)),
            doc,
            workspace,
            rows: Vec::new(),
            meetings: Vec::new(),
            greeting,
            notes,
            draft_open: None,
            coaching_open: false,
            mrkdwn_open: false,
            posted_open: false,
            scroll: ScrollHandle::new(),
            aside_scroll: ScrollHandle::new(),
            placed: Placed::default(),
            _subscriptions: subscriptions,
        };
        this.rebuild(window, cx);
        this
    }

    pub fn reset_scroll(&mut self) {
        self.bot_check = false;
        self.scroll.set_offset(point(px(0.), px(0.)));
        self.aside_scroll.set_offset(point(px(0.), px(0.)));
    }

    pub fn notes_text(&self, cx: &App) -> String {
        self.notes.state.read(cx).value().to_string()
    }

    fn plan<'a>(&self, cx: &'a App) -> Option<&'a Plan> {
        self.doc.read(cx).plan()
    }

    /// Adds and drops row inputs to match the plan, leaving the text of the ones that stay alone.
    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(plan) = self.doc.read(cx).snapshot() else {
            self.rows.clear();
            self.meetings.clear();
            return;
        };
        if self
            .rows
            .iter()
            .map(|row| row.read(cx).id)
            .eq(plan.entries.iter().map(|entry| entry.id))
            && self
                .meetings
                .iter()
                .map(|row| row.id)
                .eq(plan.meetings.iter().map(|meeting| meeting.id))
        {
            cx.notify();
            return;
        }

        let mut old: HashMap<RowId, Entity<ItemEditor>> = self.rows.drain(..).map(|row| (row.read(cx).id, row)).collect();
        for entry in &plan.entries {
            let row = old.remove(&entry.id).unwrap_or_else(|| {
                let (doc, workspace) = (self.doc.clone(), self.workspace.clone());
                cx.new(|cx| ItemEditor::new(doc, workspace, entry, window, cx))
            });
            self.rows.push(row);
        }

        let mut old: HashMap<RowId, MeetingRow> = self.meetings.drain(..).map(|row| (row.id, row)).collect();
        for meeting in &plan.meetings {
            let id = meeting.id;
            let row = old.remove(&id).unwrap_or_else(|| {
                let name = line(&meeting.name, "Daily, Refinement…", window, cx);
                let name = Field::bind(name, &self.doc, window, cx, move |plan, text| {
                    if let Some(meeting) = plan.meeting_mut(id) {
                        meeting.name = text;
                    }
                });
                let value = if meeting.minutes == 0 {
                    String::new()
                } else {
                    meeting.minutes.to_string()
                };
                let minutes = line(&value, "min", window, cx);
                minutes.update(cx, |state, cx| state.set_validator(crate::fields::digits, cx));
                let minutes = Field::bind(minutes, &self.doc, window, cx, move |plan, text| {
                    if let Some(meeting) = plan.meeting_mut(id) {
                        meeting.minutes = text.parse().unwrap_or(0);
                    }
                });
                MeetingRow { id, name, minutes }
            });
            self.meetings.push(row);
        }
        cx.notify();
    }

    /// The whole plan was swapped: every input is made anew from it, and the caret returns to the same place.
    fn rebuild(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let focused = self
            .rows
            .iter()
            .enumerate()
            .find_map(|(at, row)| row.read(cx).focused_field(window, cx).map(|field| (at, field)));
        self.rows.clear();
        self.meetings.clear();
        self.placed.borrow_mut().clear();
        self.sync(window, cx);
        let greeting = self.plan(cx).map(|plan| plan.greeting.clone()).unwrap_or_default();
        self.greeting.seed(&greeting, window, cx);
        if let Some((at, field)) = focused
            && let Some(row) = self.rows.get(at)
        {
            row.update(cx, |row, cx| row.focus_field(field, window, cx));
        }
    }

    fn reveal(&mut self, target: Target, window: &mut Window, cx: &mut Context<Self>) {
        reveal(window, cx, move |this: &Self, window| {
            let bounds = this.placed.borrow().get(&target).copied()?;
            let wide = crate::widgets::columns(window).wide;
            let scroll = if wide && target == Target::Greeting {
                &this.aside_scroll
            } else {
                &this.scroll
            };
            Some((scroll.clone(), bounds))
        });
    }

    pub fn jump(&mut self, id: RowId, field: checks::Field, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.rows.iter().find(|row| row.read(cx).id == id).cloned() else {
            return;
        };
        row.update(cx, |row, cx| row.focus_field(field, window, cx));
        self.reveal(Target::Item(id), window, cx);
    }

    pub fn jump_greeting(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.greeting.focus(window, cx);
        self.reveal(Target::Greeting, window, cx);
    }

    pub fn new_item(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // A row nobody has typed in yet is the new item.
        let blank = self
            .plan(cx)
            .and_then(|plan| plan.entries.last())
            .filter(|entry| entry.item.is_blank())
            .map(|entry| entry.id);
        let id = blank.or_else(|| {
            let mut added = None;
            self.doc
                .update(cx, |doc, cx| doc.edit(cx, |plan| added = Some(plan.add_item(Item::default()))));
            added
        });
        let Some(id) = id else { return };
        // The event that adds the row arrives after this call returns.
        self.sync(window, cx);
        self.jump(id, checks::Field::Title, window, cx);
    }

    pub fn move_focused(&mut self, by: isize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self
            .rows
            .iter()
            .map(|row| row.read(cx))
            .find(|row| row.focus.contains_focused(window, cx))
            .map(|row| row.id)
        else {
            return;
        };
        self.doc.update(cx, |doc, cx| {
            doc.edit(cx, |plan| {
                plan.move_entry(id, by);
            })
        });
        self.reveal(Target::Item(id), window, cx);
    }

    pub fn placed_at(&self, target: Target) -> impl Fn(Bounds<Pixels>, &mut Window, &mut App) + 'static {
        let placed = self.placed.clone();
        move |bounds, _, _| {
            placed.borrow_mut().insert(target, bounds);
        }
    }
}

impl Render for PlanView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.language != language() {
            self.language = language();
            self.greeting.placeholder(greeting_placeholder(), window, cx);
            self.notes.placeholder(notes_placeholder(), window, cx);
        }
        let Some(workspace) = self.workspace.upgrade() else {
            return div().into_any_element();
        };
        if self.plan(cx).is_none() {
            return div().into_any_element();
        }
        let main = self.render_main(&workspace, window, cx);
        let (aside, footer) = self.render_summary(&workspace, window, cx);
        panes(
            Panes {
                main,
                aside,
                footer: Some(footer),
                scroll: &self.scroll,
                aside_scroll: &self.aside_scroll,
                aside_label: tr("Resumo e prévia do plano", "Plan summary and preview"),
            },
            window,
            cx,
        )
    }
}

/// One row of the list, remembering where it was drawn.
pub fn placed_row(row: Entity<ItemEditor>, view: &PlanView, id: RowId) -> gpui_kit::Div {
    div().w_full().child(row).on_prepaint(view.placed_at(Target::Item(id)))
}
