//! The to-do tab: the plan's items as a checklist with subtasks, and the mid-day update built from it.

use std::collections::HashMap;

use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Input, InputEvent, InputMode, Textarea, TextareaMode};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Entity, FontWeight, Role, ScrollHandle, SharedString, Subscription, TestSupportExt as _, WeakEntity, Window, div,
    point, px, relative,
};
use planner_core::clock::fmt_minutes;
use planner_core::message::{Message, progress_message};
use planner_core::plan::{Entry, Plan, RowId, Status, Subtask};

use crate::document::{Document, DocumentEvent};
use crate::fields::{Field, area, line};
use crate::panels::copy_footer;
use crate::slack;
use crate::theme::Palette;
use crate::widgets::{Kind, Panes, aside_section, badge, button, heading_band, icon_button, label, panes, pressable, text_button};
use crate::workspace::{Tab, Workspace};

struct SubtaskRow {
    id: String,
    title: Field<InputMode>,
}

struct TodoRow {
    note: Field<TextareaMode>,
    new: Field<InputMode>,
    subtasks: Vec<SubtaskRow>,
    _enter: Subscription,
}

pub struct TodoView {
    doc: Entity<Document>,
    workspace: WeakEntity<Workspace>,
    rows: HashMap<RowId, TodoRow>,
    heading: Field<TextareaMode>,
    scroll: ScrollHandle,
    aside_scroll: ScrollHandle,
    _subscriptions: Vec<Subscription>,
}

impl TodoView {
    pub fn new(doc: Entity<Document>, workspace: WeakEntity<Workspace>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let heading_state = area("", "Escreva uma abertura…", (1, 6), window, cx);
        let heading = Field::bind(heading_state, &doc, window, cx, |plan, text| plan.update_heading = Some(text));
        let subscriptions = vec![cx.subscribe_in(&doc, window, |this, _, event, window, cx| {
            if let DocumentEvent::Replaced = event {
                this.rows.clear();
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
            doc,
            workspace,
            rows: HashMap::new(),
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
        let entries: Vec<Entry> = match self.doc.read(cx).plan() {
            Some(plan) => plan.titled().map(|(_, entry)| entry.clone()).collect(),
            None => Vec::new(),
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
            if !self.rows.contains_key(&id) {
                let row = self.new_row(entry, window, cx);
                self.rows.insert(id, row);
            }
            let Some(row) = self.rows.get_mut(&id) else { continue };
            let mut old: HashMap<String, SubtaskRow> = row.subtasks.drain(..).map(|task| (task.id.clone(), task)).collect();
            let mut subtasks = Vec::new();
            for task in &entry.review.subtasks {
                subtasks.push(old.remove(&task.id).unwrap_or_else(|| {
                    let task_id = task.id.clone();
                    let state = line(&task.title, "Subtarefa", window, cx);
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

    fn new_row(&mut self, entry: &Entry, window: &mut Window, cx: &mut Context<Self>) -> TodoRow {
        let id = entry.id;
        let note = area(&entry.review.progress_note, "O que avançou? Há algum bloqueio?", (2, 8), window, cx);
        let note = Field::bind(note, &self.doc, window, cx, move |plan, text| {
            if let Some(entry) = plan.entry_mut(id) {
                entry.review.progress_note = text;
            }
        });
        let new = Field::watch(line("", "Nova subtarefa", window, cx), window, cx, |_: &mut Self, _, _, _| {});
        let enter = cx.subscribe_in(&new.state, window, move |this, _, event: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { .. } = event {
                this.add_subtask(id, window, cx);
            }
        });
        TodoRow {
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

    fn render_item(&self, index: usize, entry: &Entry, first: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        let p = Palette::of(cx);
        let row = self.rows.get(&entry.id)?;
        let (id, key) = (entry.id, entry.id.as_u64());
        let done = entry.review.status == Status::Done;
        let title: SharedString = entry.item.title.trim().to_string().into();
        let url = entry.item.url.trim().to_string();
        let end_state = entry.item.end_state.trim().to_string();
        let status = match entry.review.status {
            Status::Partial => Some(badge(p.warn, Some("half-circle"), "parcial")),
            Status::NotDone => Some(badge(p.danger, Some("x-circle"), "não feito")),
            Status::Done | Status::Unset => None,
        };
        let title_view = if url.is_empty() {
            div().min_w_0().child(title.clone()).into_any_element()
        } else {
            let open = url.clone();
            pressable(("todo-link", key), format!("Abrir o link: {title}"), cx)
                .role(Role::Link)
                .min_w_0()
                .text_color(if done { p.subtle } else { p.accented.fg })
                .on_click(move |_, _, cx| cx.open_url(&open))
                .child(title.clone())
                .into_any_element()
        };
        let head = div()
            .w_full()
            .flex()
            .items_start()
            .gap(px(12.))
            .py(px(12.))
            .child(
                div().pt(px(2.)).child(
                    Checkbox::new(("todo-done", key))
                        .checked(done)
                        .accessibility_label(format!("Concluir o item {}: {title}", index + 1))
                        .on_click(cx.listener(move |this, on: &bool, _, cx| {
                            let on = *on;
                            this.edit_entry(id, cx, |entry| entry.set_done(on));
                        })),
                ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                div()
                                    .min_w_0()
                                    .text_size(px(15.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .when(done, |this| this.line_through().text_color(p.subtle))
                                    .child(title_view),
                            )
                            .children(status)
                            .child(div().flex_1())
                            .when(entry.item.timebox_min > 0, |this| {
                                this.child(
                                    div()
                                        .text_size(px(13.))
                                        .text_color(p.muted)
                                        .child(fmt_minutes(entry.item.timebox_min)),
                                )
                            }),
                    )
                    .when(!end_state.is_empty(), |this| {
                        this.child(
                            div()
                                .mt(px(2.))
                                .text_size(px(12.))
                                .line_height(px(17.))
                                .text_color(if done { p.subtle } else { p.muted })
                                .child(end_state.clone()),
                        )
                    }),
            );

        let subtasks = &entry.review.subtasks;
        let done_tasks = subtasks.iter().filter(|task| task.done).count();
        let tasks = row.subtasks.iter().enumerate().filter_map(|(n, field)| {
            let task = subtasks.iter().find(|task| task.id == field.id)?;
            let (checked, name) = (task.done, task.title.clone());
            let (check_id, remove_id) = (field.id.clone(), field.id.clone());
            let element_key = SharedString::from(format!("{key}-{}", field.id));
            Some(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        Checkbox::new(gpui_kit::ElementId::Name(format!("sub-{element_key}").into()))
                            .checked(checked)
                            .accessibility_label(format!("Concluir {name}"))
                            .on_click(cx.listener(move |this, on: &bool, _, cx| {
                                let (on, task_id) = (*on, check_id.clone());
                                this.doc.update(cx, |doc, cx| {
                                    doc.edit(cx, |plan| {
                                        if let Some(task) = subtask(plan, id, &task_id) {
                                            task.done = on;
                                        }
                                    })
                                });
                            })),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .when(checked, |this| this.line_through().text_color(p.muted))
                            .child(
                                Input::new(&field.title.state)
                                    .aria_label(format!("Subtarefa {}", n + 1))
                                    .text_size(px(13.)),
                            ),
                    )
                    .child(
                        icon_button(
                            gpui_kit::ElementId::Name(format!("sub-remove-{element_key}").into()),
                            "x",
                            format!("Remover {name}"),
                            Kind::Ghost,
                            cx,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.edit_entry(id, cx, |entry| entry.review.subtasks.retain(|task| task.id != remove_id));
                        })),
                    ),
            )
        });
        let tasks: Vec<_> = tasks.collect();

        let add = div()
            .w_full()
            .mt(px(4.))
            .flex()
            .items_center()
            .gap(px(8.))
            .child(
                div().id(("new-subtask", key)).test_support().flex_1().min_w_0().child(
                    Input::new(&row.new.state)
                        .aria_label(format!("Nova subtarefa de {title}"))
                        .text_size(px(13.)),
                ),
            )
            .child(
                button(("add-subtask", key), format!("Adicionar subtarefa de {title}"), Kind::Secondary, cx)
                    .h(px(28.))
                    .px(px(8.))
                    .child(label(Some("plus"), "Adicionar"))
                    .on_click(cx.listener(move |this, _, window, cx| this.add_subtask(id, window, cx))),
            );

        Some(
            div()
                .w_full()
                .pb(px(16.))
                .when(!first, |this| this.border_t_1().border_color(p.line))
                .child(head)
                .child(
                    div()
                        .w_full()
                        .pl(px(28.))
                        .flex()
                        .flex_col()
                        .gap(px(12.))
                        .child(
                            div()
                                .w_full()
                                .flex()
                                .flex_col()
                                .gap(px(4.))
                                .when(!subtasks.is_empty(), |this| {
                                    this.child(
                                        div()
                                            .text_size(px(12.))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(p.muted)
                                            .child(format!("Subtarefas · {done_tasks} de {}", subtasks.len())),
                                    )
                                })
                                .children(tasks)
                                .child(add),
                        )
                        .child(
                            div()
                                .w_full()
                                .flex()
                                .flex_col()
                                .gap(px(4.))
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(p.muted)
                                        .child("Atualização para o Slack"),
                                )
                                .child(
                                    div().id(("progress-note", key)).test_support().w_full().child(
                                        Textarea::new(&row.note.state)
                                            .aria_label(format!("Atualização para o Slack do item {}", index + 1))
                                            .text_size(px(13.))
                                            .line_height(px(20.)),
                                    ),
                                ),
                        ),
                )
                .into_any_element(),
        )
    }

    fn render_main(&self, plan: &Plan, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = Palette::of(cx);
        let progress = plan.progress();
        let mut summary = format!("{} de {} feitos", progress.done, progress.total);
        if progress.total_min > 0 {
            summary += &format!(" · {} de {}", fmt_minutes(progress.done_min), fmt_minutes(progress.total_min));
        }
        let main = div()
            .w_full()
            .flex()
            .flex_col()
            .child(heading_band("To-do do dia", summary, window));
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
                        .child(
                            div()
                                .text_center()
                                .child("Nenhum item no plano. Monte o plano na aba Plano da manhã e ele aparece aqui."),
                        )
                        .child(
                            text_button("go-to-plan", None, "Ir para o plano", Kind::Secondary, cx).on_click(move |_, window, cx| {
                                weak.update(cx, |workspace, cx| workspace.select_tab(Tab::Plan, window, cx)).ok();
                            }),
                        ),
                )
                .into_any_element();
        }
        let ratio = progress.done as f32 / progress.total as f32;
        let bar_name = format!("Itens feitos: {} de {}", progress.done, progress.total);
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
        let p = Palette::of(cx);
        let Some(workspace) = self.workspace.upgrade() else {
            return div().into_any_element();
        };
        let Some(plan) = self.doc.read(cx).plan().cloned() else {
            return div().into_any_element();
        };
        let main = self.render_main(&plan, window, cx);
        let message = progress_message(&plan);

        let include = aside_section("Atualização do plano", None, None)
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(p.muted)
                    .child("Inclua itens com subtarefas, status ou uma atualização."),
            )
            .children(plan.titled().map(|(_, entry)| {
                let id = entry.id;
                let title = entry.item.title.clone();
                div().w_full().mt(px(10.)).child(
                    Checkbox::new(("include", id.as_u64()))
                        .checked(!entry.review.exclude_from_update)
                        .accessibility_label(format!("Incluir na atualização: {title}"))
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
        let preview = aside_section("Prévia no Slack", None, channel)
            .child(slack::preview(
                &shown,
                tracked.map(|t| t.name.as_str()),
                &self.heading,
                "Título da atualização do plano",
                cx,
            ))
            .when(message.is_none(), |this| {
                this.child(
                    div()
                        .mt(px(8.))
                        .text_size(px(13.))
                        .text_color(p.muted)
                        .child("Nenhuma atualização para compartilhar."),
                )
            })
            .into_any_element();

        let footer = message.map(|_| copy_footer(&self.workspace, "Copiar atualização", "Cole na thread do plano no Slack.", cx));
        panes(
            Panes {
                main,
                aside: vec![include, preview],
                footer,
                scroll: &self.scroll,
                aside_scroll: &self.aside_scroll,
                aside_label: "Atualização do plano",
            },
            window,
            cx,
        )
    }
}

fn subtask<'a>(plan: &'a mut Plan, entry: RowId, id: &str) -> Option<&'a mut Subtask> {
    plan.entry_mut(entry)?.review.subtasks.iter_mut().find(|task| task.id == id)
}
