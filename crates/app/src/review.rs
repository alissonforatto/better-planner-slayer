//! The end-of-day review: a status, a note and a next step per item, and the message built from them.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gpui_kit::component::ElementExt as _;
use gpui_kit::component::input::{Input, InputMode, Textarea, TextareaMode};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Bounds, Context, Entity, FocusHandle, FontWeight, Pixels, Role, ScrollHandle, SharedString, Subscription,
    TestSupportExt as _, WeakEntity, Window, div, point, px,
};
use planner_core::checks::{self, Severity, check_review};
use planner_core::clock::fmt_minutes;
use planner_core::message::{Message, review_message};
use planner_core::plan::{Entry, Plan, RowId, Status};

use crate::document::{Document, DocumentEvent};
use crate::fields::{Field, area, line};
use crate::panels::{copy_footer, reveal};
use crate::slack;
use crate::theme::Palette;
use crate::widgets::{
    Kind, Panes, aside_section, badge, button, check_icon, heading_band, icon, label, number_chip, panes, pressable, section, status_tone,
};
use crate::workspace::Workspace;

const DONE_PLACEHOLDER: &str = "Qual foi o resultado? Inclua um link ou evidência.";
const NOT_DONE_PLACEHOLDER: &str = "O que ficou pendente e por quê?";

struct ReviewRow {
    note: Field<TextareaMode>,
    next: Field<InputMode>,
    status: FocusHandle,
    /// Which wording the note's placeholder has, so it is only changed when the status crosses "feito".
    asks_evidence: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Target {
    Item(RowId),
    Learning,
}

pub struct ReviewView {
    doc: Entity<Document>,
    workspace: WeakEntity<Workspace>,
    rows: HashMap<RowId, ReviewRow>,
    unplanned: Field<TextareaMode>,
    learning: Field<TextareaMode>,
    heading: Field<TextareaMode>,
    scroll: ScrollHandle,
    aside_scroll: ScrollHandle,
    placed: Rc<RefCell<HashMap<Target, Bounds<Pixels>>>>,
    _subscriptions: Vec<Subscription>,
}

impl ReviewView {
    pub fn new(doc: Entity<Document>, workspace: WeakEntity<Workspace>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let unplanned = area("", "O que surgiu fora do plano e quanto tempo levou?", (2, 8), window, cx);
        let unplanned = Field::bind(unplanned, &doc, window, cx, |plan, text| plan.unplanned = text);
        let learning = area("", "O que você faria diferente amanhã?", (2, 8), window, cx);
        let learning = Field::bind(learning, &doc, window, cx, |plan, text| plan.learning = text);
        let heading = area("", "Escreva uma abertura…", (1, 6), window, cx);
        let heading = Field::bind(heading, &doc, window, cx, |plan, text| plan.review_heading = Some(text));
        let subscriptions = vec![cx.subscribe_in(&doc, window, |this, _, event, window, cx| {
            if let DocumentEvent::Replaced = event {
                this.rows.clear();
                this.seed(window, cx);
            }
            this.sync(window, cx);
        })];
        let mut this = Self {
            doc,
            workspace,
            rows: HashMap::new(),
            unplanned,
            learning,
            heading,
            scroll: ScrollHandle::new(),
            aside_scroll: ScrollHandle::new(),
            placed: Rc::default(),
            _subscriptions: subscriptions,
        };
        this.seed(window, cx);
        this.sync(window, cx);
        this
    }

    pub fn reset_scroll(&mut self) {
        self.scroll.set_offset(point(px(0.), px(0.)));
        self.aside_scroll.set_offset(point(px(0.), px(0.)));
    }

    fn seed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(plan) = self.doc.read(cx).plan() else { return };
        let (unplanned, learning, heading) = (plan.unplanned.clone(), plan.learning.clone(), plan.review_heading().to_string());
        self.unplanned.seed(&unplanned, window, cx);
        self.learning.seed(&learning, window, cx);
        self.heading.seed(&heading, window, cx);
    }

    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let entries: Vec<Entry> = self.doc.read(cx).plan().map(|plan| plan.entries.clone()).unwrap_or_default();
        self.rows.retain(|id, _| entries.iter().any(|e| e.id == *id));
        for entry in entries.iter().filter(|e| e.has_title()) {
            let id = entry.id;
            if self.rows.contains_key(&id) {
                continue;
            }
            let note = area(&entry.review.note, NOT_DONE_PLACEHOLDER, (2, 8), window, cx);
            let note = Field::bind(note, &self.doc, window, cx, move |plan, text| {
                if let Some(entry) = plan.entry_mut(id) {
                    entry.review.note = text;
                }
            });
            let next = line(&entry.review.next, "Qual é o próximo passo e quando será feito?", window, cx);
            let next = Field::bind(next, &self.doc, window, cx, move |plan, text| {
                if let Some(entry) = plan.entry_mut(id) {
                    entry.review.next = text;
                }
            });
            let asks_evidence = false;
            self.rows.insert(
                id,
                ReviewRow {
                    note,
                    next,
                    status: cx.focus_handle().tab_stop(true),
                    asks_evidence,
                },
            );
        }
        cx.notify();
    }

    fn update_placeholders(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(plan) = self.doc.read(cx).plan() else { return };
        let done: Vec<(RowId, bool)> = plan.entries.iter().map(|e| (e.id, e.review.status == Status::Done)).collect();
        for (id, done) in done {
            let Some(row) = self.rows.get_mut(&id).filter(|row| row.asks_evidence != done) else {
                continue;
            };
            row.asks_evidence = done;
            let text = if done { DONE_PLACEHOLDER } else { NOT_DONE_PLACEHOLDER };
            row.note.state.update(cx, |state, cx| state.set_placeholder(text, window, cx));
        }
    }

    fn set_status(&mut self, id: RowId, status: Status, cx: &mut Context<Self>) {
        self.doc.update(cx, |doc, cx| {
            doc.edit(cx, |plan| {
                if let Some(entry) = plan.entry_mut(id) {
                    entry.set_status(status);
                }
            })
        });
    }

    fn jump(&mut self, id: Option<RowId>, field: Option<checks::Field>, window: &mut Window, cx: &mut Context<Self>) {
        let target = match id {
            Some(id) => {
                let Some(row) = self.rows.get(&id) else { return };
                match field {
                    Some(checks::Field::Status) => row.status.focus(window, cx),
                    Some(checks::Field::Next) => row.next.focus(window, cx),
                    _ => row.note.focus(window, cx),
                }
                Target::Item(id)
            }
            None => {
                self.learning.focus(window, cx);
                Target::Learning
            }
        };
        reveal(window, cx, move |this: &Self, _| {
            Some((this.scroll.clone(), this.placed.borrow().get(&target).copied()?))
        });
    }

    fn placed_at(&self, target: Target) -> impl Fn(Bounds<Pixels>, &mut Window, &mut gpui_kit::App) + 'static {
        let placed = self.placed.clone();
        move |bounds, _, _| {
            placed.borrow_mut().insert(target, bounds);
        }
    }

    fn render_item(&self, index: usize, entry: &Entry, first: bool, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let p = Palette::of(cx);
        let row = self.rows.get(&entry.id)?;
        let (id, key, n) = (entry.id, entry.id.as_u64(), index + 1);
        let indent = px(if f32::from(window.viewport_size().width) >= 640. { 32. } else { 0. });
        let done = entry.review.status == Status::Done;
        let end_state = entry.item.end_state.trim();
        let note_label = if done { "Evidência" } else { "O que aconteceu e por quê" };

        let statuses = [
            (Status::Done, "feito", "check-circle", p.ok, "status-done"),
            (Status::Partial, "parcial", "half-circle", p.warn, "status-partial"),
            (Status::NotDone, "não feito", "x-circle", p.danger, "status-not-done"),
        ];
        let chips = statuses.into_iter().enumerate().map(|(k, (status, text, glyph, tone, element))| {
            let on = entry.review.status == status;
            button(
                (element, key),
                format!("{text}: item {n}"),
                if on { Kind::Toned(tone) } else { Kind::Secondary },
                cx,
            )
            .h(px(28.))
            .px(px(10.))
            .toggled(on)
            .when(k == 0, |this| this.track_focus(&row.status))
            .child(label(Some(glyph), text))
            .on_click(cx.listener(move |this, _, _, cx| this.set_status(id, status, cx)))
        });
        let chips: Vec<_> = chips.collect();
        let field_label = |text: &'static str| {
            div()
                .mb(px(4.))
                .text_size(px(12.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.muted)
                .child(text)
        };

        Some(
            div()
                .id(("review-item", key))
                .test_support()
                .role(Role::ListItem)
                .aria_label(format!("Revisão do item {n}"))
                .w_full()
                .py(px(16.))
                .when(!first, |this| this.border_t_1().border_color(p.line))
                .child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(number_chip(n, cx))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(px(15.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(entry.item.title.clone()),
                        )
                        .when(entry.item.timebox_min > 0, |this| {
                            this.child(
                                div()
                                    .text_size(px(13.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(fmt_minutes(entry.item.timebox_min)),
                            )
                        }),
                )
                .child(div().mt(px(4.)).pl(indent).text_size(px(13.)).text_color(p.muted).child(format!(
                    "Fim do dia planejado: {}",
                    if end_state.is_empty() { "—" } else { end_state }
                )))
                .child(div().mt(px(12.)).pl(indent).flex().flex_wrap().gap(px(6.)).children(chips))
                .child(
                    div()
                        .mt(px(12.))
                        .pl(indent)
                        .flex()
                        .flex_col()
                        .gap(px(12.))
                        .child(
                            div().w_full().child(field_label(note_label)).child(
                                div().id(("review-note", key)).test_support().w_full().child(
                                    Textarea::new(&row.note.state)
                                        .bg(p.field)
                                        .aria_label(format!("{note_label} do item {n}"))
                                        .text_size(px(13.))
                                        .line_height(px(20.)),
                                ),
                            ),
                        )
                        .when(!done, |this| {
                            this.child(
                                div().w_full().child(field_label("Próximo passo")).child(
                                    div().id(("review-next", key)).test_support().w_full().child(
                                        Input::new(&row.next.state)
                                            .bg(p.field)
                                            .aria_label(format!("Próximo passo do item {n}"))
                                            .text_size(px(13.)),
                                    ),
                                ),
                            )
                        }),
                )
                .on_prepaint(self.placed_at(Target::Item(id)))
                .into_any_element(),
        )
    }

    fn render_main(&self, plan: &Plan, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = Palette::of(cx);
        let total = plan.titled().count();
        let set = plan.titled().filter(|(_, e)| e.review.status != Status::Unset).count();
        let items: Vec<_> = plan
            .titled()
            .enumerate()
            .filter_map(|(at, (index, entry))| self.render_item(index, entry, at == 0, window, cx))
            .collect();
        let closing = |name: &'static str, hint: &'static str, id: &'static str, field: &Field<TextareaMode>| {
            div()
                .w_full()
                .child(
                    div()
                        .mb(px(4.))
                        .flex()
                        .flex_wrap()
                        .gap(px(6.))
                        .text_size(px(12.))
                        .child(div().font_weight(FontWeight::MEDIUM).text_color(p.muted).child(name))
                        .child(div().text_color(p.subtle).child(hint)),
                )
                .child(
                    div().id(id).test_support().w_full().child(
                        Textarea::new(&field.state)
                            .bg(p.field)
                            .aria_label(name)
                            .text_size(px(13.))
                            .line_height(px(20.)),
                    ),
                )
        };
        div()
            .w_full()
            .flex()
            .flex_col()
            .child(heading_band(
                "Revisão do dia",
                format!("{set} de {total} com status definido"),
                window,
            ))
            .when(total == 0, |this| {
                this.child(
                    div()
                        .w_full()
                        .mb(px(24.))
                        .p(px(24.))
                        .rounded(px(6.))
                        .border_1()
                        .border_dashed()
                        .border_color(p.line_strong)
                        .text_center()
                        .text_size(px(13.))
                        .text_color(p.muted)
                        .child("Nenhum item no plano de hoje. Monte o plano primeiro."),
                )
            })
            .children(items)
            .child(
                div().w_full().mt(px(8.)).child(
                    section("Fechamento", None, cx).child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(12.))
                            .child(closing(
                                "Não planejado",
                                "o que tomou tempo e não estava no plano",
                                "unplanned",
                                &self.unplanned,
                            ))
                            .child(
                                closing("Aprendizado", "o que muda no plano de amanhã", "learning", &self.learning)
                                    .on_prepaint(self.placed_at(Target::Learning)),
                            ),
                    ),
                ),
            )
            .into_any_element()
    }
}

impl Render for ReviewView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::of(cx);
        let Some(workspace) = self.workspace.upgrade() else {
            return div().into_any_element();
        };
        let Some(plan) = self.doc.read(cx).plan().cloned() else {
            return div().into_any_element();
        };
        self.update_placeholders(window, cx);
        let main = self.render_main(&plan, window, cx);
        let pending = check_review(&plan);
        let message = review_message(&plan);
        let count = pending.len();
        let worst = pending.iter().map(|c| c.severity).max().unwrap_or(Severity::Warn);

        let mut list = div().w_full().flex().flex_col().gap(px(4.));
        for (i, check) in pending.iter().enumerate() {
            let body = div()
                .flex()
                .items_start()
                .gap(px(8.))
                .text_size(px(13.))
                .child(div().pt(px(2.)).child(check_icon(check.severity, 16., cx)))
                .child(div().flex_1().min_w_0().child(check.text.clone()));
            let (id, field) = (check.entry, check.field);
            list = list.child(if id.is_some() || field == Some(checks::Field::Learning) {
                pressable(("review-pending", i), check.text.clone(), cx)
                    .w_full()
                    .py(px(4.))
                    .hover(|style| style.bg(p.hover))
                    .on_click(cx.listener(move |this, _, window, cx| this.jump(id, field, window, cx)))
                    .child(body)
                    .into_any_element()
            } else {
                div().py(px(6.)).px(px(2.)).child(body).into_any_element()
            });
        }
        let body = if count == 0 {
            div()
                .id("review-complete")
                .test_support()
                .role(Role::Status)
                .aria_label("Revisão completa.")
                .flex()
                .items_center()
                .gap(px(8.))
                .text_size(px(13.))
                .child(icon("check-circle", 16.).text_color(p.ok.fg))
                .child("Revisão completa.")
                .into_any_element()
        } else {
            list.into_any_element()
        };
        let total = (count > 0).then(|| badge(status_tone(worst, cx), None, count.to_string()).into_any_element());
        let pendings = aside_section("Pendências", total, None).child(body).into_any_element();

        let context = workspace.read(cx).context.value.clone();
        let tracked = context.as_ref().and_then(|context| context.tracked.as_ref());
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
        let shown = message.clone().unwrap_or_else(|| Message {
            heading: plan.review_heading().to_string(),
            blocks: Vec::new(),
            compact: false,
        });
        let preview = aside_section("Prévia no Slack", None, channel)
            .child(slack::preview(
                &shown,
                tracked.map(|t| t.name.as_str()),
                &self.heading,
                "Título da revisão do dia",
                cx,
            ))
            .when(message.is_none(), |this| {
                this.child(div().mt(px(8.)).text_size(px(13.)).text_color(p.muted).child(SharedString::from(
                    "Selecione o status de um item ou preencha o fechamento para copiar a revisão.",
                )))
            })
            .into_any_element();

        let footer = message.map(|_| {
            let text = match count {
                0 => "Copiar · pronto".to_string(),
                1 => "Copiar · 1 pendência".to_string(),
                n => format!("Copiar · {n} pendências"),
            };
            copy_footer(
                &self.workspace,
                text,
                "Cole na thread do plano. Amanhã, os itens pendentes aparecem como sugestões.",
                cx,
            )
        });
        panes(
            Panes {
                main,
                aside: vec![pendings, preview],
                footer,
                scroll: &self.scroll,
                aside_scroll: &self.aside_scroll,
                aside_label: "Resumo e prévia da revisão",
            },
            window,
            cx,
        )
    }
}
