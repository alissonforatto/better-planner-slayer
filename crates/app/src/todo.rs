//! The to-do tab: the plan's items as a checklist with subtasks, and the mid-day update built from it.

use planner_core::i18n::{Language, language, tr};
use std::collections::HashMap;

use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Input, InputEvent, InputMode, Textarea, TextareaMode};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Entity, FontWeight, Role, ScrollHandle, SharedString, Subscription, TestSupportExt as _, WeakEntity, Window, div,
    point, px, relative,
};
use jiff::civil::Date;
use planner_core::clock::fmt_minutes;
use planner_core::message::{Message, progress_message};
use planner_core::plan::{Entry, Plan, RowId, Status, Subtask};

use crate::document::{Document, DocumentEvent};
use crate::fields::{Field, area, line};
use crate::panels::copy_footer;
use crate::slack;
use crate::theme::Palette;
use crate::widgets::{Kind, Panes, aside_section, badge, button, icon_button, label, page_heading, panes, pressable, text_button};
use crate::workspace::{Tab, Workspace};

mod row;

struct SubtaskRow {
    id: String,
    title: Field<InputMode>,
}

struct TodoRow {
    key: DraftKey,
    note: Field<TextareaMode>,
    new: Field<InputMode>,
    subtasks: Vec<SubtaskRow>,
    _enter: Subscription,
}

/// Day and item title. Row ids are new on every load, so they cannot find a row again.
type DraftKey = (Date, String);

fn heading_placeholder() -> &'static str {
    tr("Escreva uma abertura…", "Write an opening…")
}
fn progress_placeholder() -> &'static str {
    tr("O que avançou? Há algum bloqueio?", "What moved forward? Are there any blockers?")
}
fn subtask_placeholder() -> &'static str {
    tr("Subtarefa", "Subtask")
}
fn new_subtask_placeholder() -> &'static str {
    tr("Nova subtarefa", "New subtask")
}

pub struct TodoView {
    language: Language,
    doc: Entity<Document>,
    workspace: WeakEntity<Workspace>,
    rows: HashMap<RowId, TodoRow>,
    /// Subtasks typed and not yet added, kept while their rows are gone (another day, a reload).
    drafts: HashMap<DraftKey, String>,
    heading: Field<TextareaMode>,
    scroll: ScrollHandle,
    aside_scroll: ScrollHandle,
    _subscriptions: Vec<Subscription>,
}

impl TodoView {
    pub fn new(doc: Entity<Document>, workspace: WeakEntity<Workspace>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let heading_state = area("", heading_placeholder(), (1, 6), window, cx);
        let heading = Field::bind(heading_state, &doc, window, cx, |plan, text| plan.update_heading = Some(text));
        let subscriptions = vec![cx.subscribe_in(&doc, window, |this, _, event, window, cx| {
            if let DocumentEvent::Replaced = event {
                for (_, row) in this.rows.drain() {
                    let text = row.new.state.read(cx).value();
                    if !text.trim().is_empty() {
                        this.drafts.insert(row.key, text.to_string());
                    }
                }
                let text = this
                    .doc
                    .read(cx)
                    .plan()
                    .map(|plan| plan.update_heading().to_string())
                    .unwrap_or_default();
                this.heading.seed(&text, window, cx);
            }
            this.sync(window, cx);
        })];
        let mut this = Self {
            language: language(),
            doc,
            workspace,
            rows: HashMap::new(),
            drafts: HashMap::new(),
            heading,
            scroll: ScrollHandle::new(),
            aside_scroll: ScrollHandle::new(),
            _subscriptions: subscriptions,
        };
        let text = this
            .doc
            .read(cx)
            .plan()
            .map(|plan| plan.update_heading().to_string())
            .unwrap_or_default();
        this.heading.seed(&text, window, cx);
        this.sync(window, cx);
        this
    }

    pub fn reset(&mut self, cx: &mut Context<Self>) {
        self.scroll.set_offset(point(px(0.), px(0.)));
        self.aside_scroll.set_offset(point(px(0.), px(0.)));
        cx.notify();
    }

    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (date, entries): (_, Vec<Entry>) = match self.doc.read(cx).plan() {
            Some(plan) => (Some(plan.date), plan.titled().map(|(_, entry)| entry.clone()).collect()),
            None => (None, Vec::new()),
        };
        // A row outlives a title that is briefly empty, and with it the subtask being typed.
        let kept: Vec<RowId> = self
            .doc
            .read(cx)
            .plan()
            .map(|plan| plan.entries.iter().map(|e| e.id).collect())
            .unwrap_or_default();
        self.rows.retain(|id, _| kept.contains(id));
        for entry in &entries {
            let id = entry.id;
            let Some(date) = date else { break };
            let key = (date, entry.item.title.clone());
            if !self.rows.contains_key(&id) {
                let row = self.new_row(key.clone(), entry, window, cx);
                if let Some(draft) = self.drafts.remove(&key) {
                    row.new.seed(&draft, window, cx);
                }
                self.rows.insert(id, row);
            }
            let Some(row) = self.rows.get_mut(&id) else { continue };
            row.key = key;
            let mut old: HashMap<String, SubtaskRow> = row.subtasks.drain(..).map(|task| (task.id.clone(), task)).collect();
            let mut subtasks = Vec::new();
            for task in &entry.review.subtasks {
                subtasks.push(old.remove(&task.id).unwrap_or_else(|| {
                    let task_id = task.id.clone();
                    let state = line(&task.title, subtask_placeholder(), window, cx);
                    let title = Field::bind(state, &self.doc, window, cx, move |plan, text| {
                        if let Some(task) = subtask(plan, id, &task_id) {
                            task.title = text;
                        }
                    });
                    SubtaskRow {
                        id: task.id.clone(),
                        title,
                    }
                }));
            }
            if let Some(row) = self.rows.get_mut(&id) {
                row.subtasks = subtasks;
            }
        }
        cx.notify();
    }

    fn new_row(&mut self, key: DraftKey, entry: &Entry, window: &mut Window, cx: &mut Context<Self>) -> TodoRow {
        let id = entry.id;
        let note = area(&entry.review.progress_note, progress_placeholder(), (2, 8), window, cx);
        let note = Field::bind(note, &self.doc, window, cx, move |plan, text| {
            if let Some(entry) = plan.entry_mut(id) {
                entry.review.progress_note = text;
            }
        });
        let new = Field::watch(
            line("", new_subtask_placeholder(), window, cx),
            window,
            cx,
            |_: &mut Self, _, _, _| {},
        );
        let enter = cx.subscribe_in(&new.state, window, move |this, _, event: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { .. } = event {
                this.add_subtask(id, window, cx);
            }
        });
        TodoRow {
            key,
            note,
            new,
            subtasks: Vec::new(),
            _enter: enter,
        }
    }

    fn add_subtask(&mut self, id: RowId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.rows.get(&id) else { return };
        let title = row.new.state.read(cx).value().trim().to_string();
        if title.is_empty() {
            return;
        }
        row.new.seed("", window, cx);
        row.new.focus(window, cx);
        self.doc.update(cx, |doc, cx| {
            doc.edit(cx, |plan| {
                if let Some(entry) = plan.entry_mut(id) {
                    entry.review.subtasks.push(Subtask::new(title));
                }
            })
        });
    }

    fn edit_entry(&self, id: RowId, cx: &mut Context<Self>, change: impl FnOnce(&mut Entry)) {
        self.doc.update(cx, |doc, cx| {
            doc.edit(cx, |plan| {
                if let Some(entry) = plan.entry_mut(id) {
                    change(entry);
                }
            })
        });
    }

    fn render_main(&self, plan: &Plan, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = Palette::of(cx);
        let progress = plan.progress();
        let mut summary = planner_core::trf!("{} de {} feitos", "{} of {} completed", progress.done, progress.total);
        if progress.total_min > 0 {
            summary += &planner_core::trf!(
                " · {} de {}",
                " · {} of {}",
                fmt_minutes(progress.done_min),
                fmt_minutes(progress.total_min)
            );
        }
        let main = div().w_full().flex().flex_col().child(page_heading(Tab::Todo, summary, window, cx));
        if progress.total == 0 {
            let weak = self.workspace.clone();
            return main
                .child(
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(12.))
                        .p(px(24.))
                        .rounded(px(6.))
                        .border_1()
                        .border_dashed()
                        .border_color(p.line_strong)
                        .text_size(px(13.))
                        .text_color(p.muted)
                        .child(div().text_center().child(tr(
                            "Nenhum item no plano. Monte o plano na aba Planejamento e ele aparece aqui.",
                            "The plan is empty. Build it in the Plan tab to see it here.",
                        )))
                        .child(
                            text_button("go-to-plan", None, tr("Ir para o plano", "Go to plan"), Kind::Secondary, cx).on_click(
                                move |_, window, cx| {
                                    weak.update(cx, |workspace, cx| workspace.select_tab(Tab::Plan, window, cx)).ok();
                                },
                            ),
                        ),
                )
                .into_any_element();
        }
        let ratio = progress.done as f32 / progress.total as f32;
        let bar_name = planner_core::trf!("Itens feitos: {} de {}", "Completed items: {} of {}", progress.done, progress.total);
        let items: Vec<_> = plan
            .titled()
            .enumerate()
            .filter_map(|(at, (index, entry))| self.render_item(index, entry, at == 0, cx))
            .collect();
        main.child(
            div()
                .id("progress")
                .test_support()
                .role(Role::ProgressIndicator)
                .aria_label(SharedString::from(bar_name))
                .w_full()
                .h(px(6.))
                .mb(px(8.))
                .rounded_full()
                .overflow_hidden()
                .bg(p.hover)
                .child(div().h_full().w(relative(ratio)).rounded_full().bg(p.accent)),
        )
        .children(items)
        .into_any_element()
    }
}

impl Render for TodoView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.language != language() {
            self.language = language();
            self.heading.placeholder(heading_placeholder(), window, cx);
            for row in self.rows.values() {
                row.note.placeholder(progress_placeholder(), window, cx);
                row.new.placeholder(new_subtask_placeholder(), window, cx);
                for subtask in &row.subtasks {
                    subtask.title.placeholder(subtask_placeholder(), window, cx);
                }
            }
        }
        let p = Palette::of(cx);
        let Some(workspace) = self.workspace.upgrade() else {
            return div().into_any_element();
        };
        let Some(plan) = self.doc.read(cx).plan().cloned() else {
            return div().into_any_element();
        };
        let main = self.render_main(&plan, window, cx);
        let message = progress_message(&plan);

        let include = aside_section(tr("Atualização do plano", "Plan update"), None, None)
            .child(div().text_size(px(12.)).text_color(p.muted).child(tr(
                "Inclua itens com subtarefas, status ou uma atualização.",
                "Include items with subtasks, a status, or an update.",
            )))
            .children(plan.titled().map(|(_, entry)| {
                let id = entry.id;
                let title = entry.item.title.clone();
                div().w_full().mt(px(10.)).child(
                    Checkbox::new(("include", id.as_u64()))
                        .checked(!entry.review.exclude_from_update)
                        .accessibility_label(planner_core::trf!("Incluir na atualização: {title}", "Include in update: {title}"))
                        .w_full()
                        .on_click(cx.listener(move |this, on: &bool, _, cx| {
                            let on = *on;
                            this.edit_entry(id, cx, |entry| entry.review.exclude_from_update = !on);
                        }))
                        .child(div().text_size(px(13.)).child(title)),
                )
            }))
            .into_any_element();

        let context = workspace.read(cx).context.value.clone();
        let tracked = context.as_ref().and_then(|context| context.tracked.as_ref());
        let shown = message.clone().unwrap_or_else(|| Message {
            heading: plan.update_heading().to_string(),
            blocks: Vec::new(),
            compact: true,
        });
        let channel = tracked
            .map(|tracked| tracked.channel.trim_start_matches('#').to_string())
            .filter(|channel| !channel.is_empty())
            .map(|channel| {
                div()
                    .text_size(px(12.))
                    .text_color(p.muted)
                    .child(format!("#{channel}"))
                    .into_any_element()
            });
        let preview = aside_section(tr("Prévia no Slack", "Slack preview"), None, channel)
            .child(slack::preview(
                &shown,
                tracked.map(|t| t.name.as_str()),
                &self.heading,
                tr("Título da atualização do plano", "Plan update title"),
                cx,
            ))
            .when(message.is_none(), |this| {
                this.child(
                    div()
                        .mt(px(8.))
                        .text_size(px(13.))
                        .text_color(p.muted)
                        .child(tr("Nenhuma atualização para compartilhar.", "No updates to share.")),
                )
            })
            .into_any_element();

        let footer = message.map(|_| {
            copy_footer(
                &self.workspace,
                tr("Copiar atualização", "Copy update"),
                tr("Cole na thread do plano no Slack.", "Paste into the plan thread on Slack."),
                cx,
            )
        });
        panes(
            Panes {
                main,
                aside: vec![include, preview],
                footer,
                scroll: &self.scroll,
                aside_scroll: &self.aside_scroll,
                aside_label: tr("Atualização do plano", "Plan update"),
            },
            window,
            cx,
        )
    }
}

fn subtask<'a>(plan: &'a mut Plan, entry: RowId, id: &str) -> Option<&'a mut Subtask> {
    plan.entry_mut(entry)?.review.subtasks.iter_mut().find(|task| task.id == id)
}
