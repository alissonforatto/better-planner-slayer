//! One work item: a read row while it is clean, the fields while it is blank, failing or being edited.

use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Input, InputEvent, InputMode, Textarea, TextareaMode};
use gpui_kit::component::{Disableable as _, Sizable as _};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Div, Entity, FocusHandle, FontWeight, MouseButton, Role, SharedString, Subscription, TestSupportExt as _,
    WeakEntity, Window, div, px,
};
use planner_core::ai::GradeNote;
use planner_core::checks::{self, Check, Severity};
use planner_core::clock::fmt_minutes;
use planner_core::i18n::{Language, language, tr};
use planner_core::plan::{Entry, Item, RowId};
use planner_core::settings::ThemeChoice;

use crate::document::Document;
use crate::fields::{Field, area, digits, line};
use crate::keys::{MoveItemDown, MoveItemUp};
use crate::theme::Palette;
use crate::widgets::{
    CARD_INSET, Kind, badge, button, card, card_gap, check_icon, columns, icon, icon_button, label, number_chip, pressable, quiet,
    status_tone, with_shortcut,
};
use crate::workspace::Workspace;

mod form;

const TIMEBOXES: [u32; 6] = [30, 60, 90, 120, 180, 240];
/// Below this editor width the title takes a line of its own.
const ROOMY_ROW: f32 = 672.;
/// Width of the three 28 px row controls.
const CONTROLS: f32 = 84.;

fn title_placeholder() -> &'static str {
    tr("Título da tarefa", "Task title")
}
fn url_placeholder() -> &'static str {
    tr("Cole o link da tarefa ou do documento", "Paste the task or document link")
}
fn already_done_placeholder() -> &'static str {
    tr("O que já foi concluído antes de hoje", "What was completed before today?")
}
fn end_state_placeholder() -> &'static str {
    tr("O que estará pronto ao fim do dia?", "What will be ready by the end of the day?")
}
fn validation_placeholder() -> &'static str {
    tr("Como verificar o resultado?", "How can the result be verified?")
}
fn risk_placeholder() -> &'static str {
    tr(
        "O que pode impedir a entrega? Qual é o plano alternativo?",
        "What could block delivery? What's the fallback plan?",
    )
}

struct Inputs {
    title: Field<TextareaMode>,
    url: Field<InputMode>,
    minutes: Field<InputMode>,
    already_done: Field<TextareaMode>,
    end_state: Field<TextareaMode>,
    validation: Field<TextareaMode>,
    risk: Field<TextareaMode>,
    _title_events: Subscription,
}

// Only compact rows have reusable measurements. A changed item can wrap differently
// or need validation fields, even when its ID and position stay the same.
struct CompactRow {
    item: Item,
    index: usize,
    count: usize,
    width: f32,
    scale: f32,
    /// Themes differ in typeface and padding, so a height measured under one is wrong under another.
    style: ThemeChoice,
}

pub struct ItemEditor {
    compact: Option<Box<CompactRow>>,
    language: Language,
    pub id: RowId,
    doc: Entity<Document>,
    workspace: WeakEntity<Workspace>,
    inputs: std::cell::OnceCell<Inputs>,
    timebox_focus: FocusHandle,
    pub focus: FocusHandle,
    expanded: bool,
    custom_open: bool,
    risk_open: bool,
    _subscriptions: Vec<Subscription>,
}

impl ItemEditor {
    pub fn new(
        doc: Entity<Document>,
        workspace: WeakEntity<Workspace>,
        entry: &Entry,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let id = entry.id;
        let focus = cx.focus_handle();
        let subscriptions = vec![
            cx.on_focus_in(&focus, window, |this, _, cx| {
                if this.is_open(cx) {
                    this.expanded = true;
                }
                cx.notify();
            }),
            // Leaving by keyboard collapses at once; by pointer, only when the button is released outside.
            cx.on_focus_out(&focus, window, |this, _, window, cx| {
                if window.last_input_was_keyboard() {
                    this.expanded = false;
                    cx.notify();
                }
            }),
        ];

        Self {
            compact: None,
            language: language(),
            id,
            doc,
            workspace,
            inputs: std::cell::OnceCell::new(),
            timebox_focus: cx.focus_handle().tab_stop(true),
            focus,
            expanded: false,
            custom_open: false,
            risk_open: false,
            _subscriptions: subscriptions,
        }
    }

    fn inputs(&self, entry: &Entry, window: &mut Window, cx: &mut Context<Self>) -> &Inputs {
        self.inputs.get_or_init(|| {
            let id = entry.id;
            let doc = &self.doc;
            let item = &entry.item;

            let title_state = area(&item.title, title_placeholder(), (1, 12), window, cx);
            title_state.update(cx, |state, cx| state.set_submit_on_enter(true, cx));
            let title_doc = doc.clone();
            let title = Field::watch(title_state, window, cx, move |this: &mut Self, mut text, window, cx| {
                if text.contains(['\r', '\n']) {
                    text = text.replace(['\r', '\n'], " ");
                    if let Some(inputs) = this.inputs.get() {
                        inputs.title.seed(&text, window, cx);
                    }
                }
                title_doc.update(cx, |doc, cx| set_item(doc, cx, id, |item| item.title = text));
            });
            let bind_area = |value: &str, placeholder: &str, apply: fn(&mut Item, String), window: &mut Window, cx: &mut Context<Self>| {
                let state = area(value, placeholder.to_string(), (2, 8), window, cx);
                let doc = doc.clone();
                Field::watch(state, window, cx, move |_: &mut Self, text, _, cx| {
                    doc.update(cx, |doc, cx| set_item(doc, cx, id, |item| apply(item, text)))
                })
            };
            let already_done = bind_area(
                &item.already_done,
                already_done_placeholder(),
                |item, text| item.already_done = text,
                window,
                cx,
            );
            let end_state = bind_area(
                &item.end_state,
                end_state_placeholder(),
                |item, text| item.end_state = text,
                window,
                cx,
            );
            let validation = bind_area(
                &item.validation,
                validation_placeholder(),
                |item, text| item.validation = text,
                window,
                cx,
            );
            let risk = bind_area(&item.risk, risk_placeholder(), |item, text| item.risk = text, window, cx);

            let url_state = line(&item.url, url_placeholder(), window, cx);
            let url_doc = doc.clone();
            let url = Field::watch(url_state, window, cx, move |_: &mut Self, text, _, cx| {
                url_doc.update(cx, |doc, cx| set_item(doc, cx, id, |item| item.url = text))
            });

            let minutes_state = line(&minutes_text(item.timebox_min), "min", window, cx);
            minutes_state.update(cx, |state, cx| state.set_validator(digits, cx));
            let minutes_doc = doc.clone();
            let minutes = Field::watch(minutes_state, window, cx, move |this: &mut Self, text, _, cx| {
                // Stays open while empty, so a value can be retyped.
                this.custom_open = true;
                minutes_doc.update(cx, |doc, cx| {
                    set_item(doc, cx, id, |item| item.timebox_min = text.parse().unwrap_or(0))
                })
            });

            let title_events = cx.subscribe(&title.state, |_, _, event: &InputEvent, cx| {
                if let InputEvent::PressEnter { .. } = event {
                    cx.notify();
                }
            });
            Inputs {
                title,
                url,
                minutes,
                already_done,
                end_state,
                validation,
                risk,
                _title_events: title_events,
            }
        })
    }

    pub fn can_reuse(&self, entry: &Entry, index: usize, count: usize, width: f32, scale: f32, style: ThemeChoice) -> bool {
        !self.expanded
            && self.language == language()
            && self.compact.as_ref().is_some_and(|last| {
                self.id == entry.id
                    && last.index == index
                    && last.count == count
                    && last.width == width
                    && last.scale == scale
                    && last.style == style
                    && last.item == entry.item
            })
    }

    fn entry<'a>(&self, cx: &'a gpui_kit::App) -> Option<&'a Entry> {
        let doc = self.doc.read(cx);
        doc.plan()?.entries.get(doc.position(self.id)?)
    }

    /// A task without a ticket can be complete. Keep the advisory visible on its compact row.
    fn is_open(&self, cx: &gpui_kit::App) -> bool {
        self.entry(cx).is_some_and(|entry| {
            self.expanded
                || entry.item.is_blank()
                || self
                    .doc
                    .read(cx)
                    .checks()
                    .of(self.id)
                    .iter()
                    .any(|check| check.field != Some(checks::Field::Url))
        }) || self
            .workspace
            .upgrade()
            .is_some_and(|workspace| workspace.read(cx).grade.issue(self.id).is_some())
    }

    /// What the last grade found wrong with this item, and whether the plan changed since.
    fn ai_note(&self, cx: &gpui_kit::App) -> Option<(GradeNote, bool)> {
        let workspace = self.workspace.upgrade()?;
        let grade = &workspace.read(cx).grade;
        let note = grade.issue(self.id)?.clone();
        let stale = self.doc.read(cx).grade_is_stale(&grade.result.as_ref()?.signature);
        Some((note, stale))
    }

    /// Opens the row and puts the caret in one of its fields.
    pub fn focus_field(&mut self, field: checks::Field, window: &mut Window, cx: &mut Context<Self>) {
        use checks::Field as F;
        let Some(plan) = self.doc.read(cx).snapshot() else { return };
        let Some(entry) = self.doc.read(cx).position(self.id).and_then(|index| plan.entries.get(index)) else {
            return;
        };
        self.expanded = true;
        self.risk_open |= field == F::Risk;
        let inputs = self.inputs(entry, window, cx);
        match field {
            F::Url => inputs.url.focus(window, cx),
            F::Timebox => self.timebox_focus.focus(window, cx),
            F::EndState => inputs.end_state.focus(window, cx),
            F::Validation => inputs.validation.focus(window, cx),
            F::Risk => {
                inputs.risk.focus(window, cx);
            }
            F::Greeting | F::Title | F::Status | F::Note | F::Next | F::Learning => inputs.title.focus(window, cx),
        }
        cx.notify();
    }

    /// The field with the caret, to put it back after the rows are rebuilt.
    pub fn focused_field(&self, window: &Window, cx: &gpui_kit::App) -> Option<checks::Field> {
        use checks::Field as F;
        let inputs = self.inputs.get()?;
        if inputs.title.is_focused(window, cx) {
            Some(F::Title)
        } else if inputs.url.is_focused(window, cx) {
            Some(F::Url)
        } else if inputs.end_state.is_focused(window, cx) {
            Some(F::EndState)
        } else if inputs.validation.is_focused(window, cx) {
            Some(F::Validation)
        } else if inputs.risk.is_focused(window, cx) {
            Some(F::Risk)
        } else {
            None
        }
    }

    fn set_timebox(&mut self, minutes: u32, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.id;
        if let Some(inputs) = self.inputs.get() {
            inputs.minutes.seed(&minutes_text(minutes), window, cx);
        }
        self.custom_open = false;
        self.doc
            .update(cx, |doc, cx| set_item(doc, cx, id, |item| item.timebox_min = minutes));
    }

    fn move_by(&mut self, by: isize, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.id;
        self.doc.update(cx, |doc, cx| {
            doc.edit(cx, |plan| {
                plan.move_entry(id, by);
            })
        });
        self.focus.focus(window, cx);
    }

    fn controls(&self, index: usize, count: usize, cx: &mut Context<Self>) -> Div {
        let id = self.id.as_u64();
        let up = with_shortcut(
            icon_button(("up", id), "arrow-up", tr("Subir prioridade", "Raise priority"), Kind::Ghost, cx),
            tr("Subir prioridade", "Raise priority"),
            &MoveItemUp,
        )
        .disabled(index == 0)
        .on_click(cx.listener(|this, _, window, cx| this.move_by(-1, window, cx)));
        let down = with_shortcut(
            icon_button(
                ("down", id),
                "arrow-down",
                tr("Descer prioridade", "Lower priority"),
                Kind::Ghost,
                cx,
            ),
            tr("Descer prioridade", "Lower priority"),
            &MoveItemDown,
        )
        .disabled(index + 1 >= count)
        .on_click(cx.listener(|this, _, window, cx| this.move_by(1, window, cx)));
        let remove = icon_button(("remove", id), "x", tr("Remover item", "Remove item"), Kind::Danger, cx).on_click(cx.listener(
            |this, _, _, cx| {
                let id = this.id;
                this.doc.update(cx, |doc, cx| doc.remove(cx, |plan| plan.remove_entry(id)));
            },
        ));
        div().flex().flex_none().child(up).child(down).child(remove)
    }

    fn render_read_row(&self, entry: &Entry, index: usize, count: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = Palette::of(cx);
        let roomy = columns(window).main >= ROOMY_ROW + CARD_INSET;
        let n = index + 1;
        let key = self.id.as_u64();
        let title: SharedString = entry.item.title.trim().to_string().into();
        let url = entry.item.url.trim().to_string();
        let title_view = if url.is_empty() {
            div().min_w_0().child(title.clone()).into_any_element()
        } else {
            let open = url.clone();
            pressable(
                ("open-link", key),
                planner_core::trf!("Abrir o link do item {n}: {title}", "Open the link for item {n}: {title}"),
                cx,
            )
            .role(Role::Link)
            .ml(px(-2.))
            .min_w_0()
            .underline()
            .text_decoration_color(p.line_strong)
            .occlude()
            .on_click(move |_, _, cx| {
                cx.stop_propagation();
                cx.open_url(&open)
            })
            .child(title.clone())
            .into_any_element()
        };
        let head = div()
            .w_full()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.))
            .child(number_chip(n, cx))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(15.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(div().min_w_0().child(title_view)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .when(!roomy, |this| this.w_full().pl(px(32.)).justify_between())
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(fmt_minutes(entry.item.timebox_min)),
                            )
                            .child(
                                if entry.item.url.trim().is_empty()
                                    && self
                                        .doc
                                        .read(cx)
                                        .checks()
                                        .of(self.id)
                                        .iter()
                                        .any(|check| check.field == Some(checks::Field::Url))
                                {
                                    badge(p.warn, None, tr("Sem link", "No link"))
                                } else {
                                    badge(p.ok, Some("check-circle"), "ok")
                                },
                            ),
                    )
                    .child(div().occlude().child(self.controls(index, count, cx))),
            );
        // Wide enough for the longer label on one line, in either language and typeface.
        let term_width = match (language(), p.font == crate::theme::MONO) {
            (Language::En, false) => 116.,
            (Language::En, true) => 136.,
            (_, false) => 68.,
            (_, true) => 80.,
        };
        let summary = |term: &'static str, text: &str| {
            div()
                .flex()
                .gap(px(8.))
                .child(div().flex_none().w(px(term_width)).text_color(p.subtle).child(term))
                .child(div().flex_1().min_w_0().truncate().child(text.replace('\n', " ")))
        };
        // The cover takes every click the title link and the controls do not.
        let inset = px(if p.compact() { -10. } else { -16. });
        div()
            .relative()
            .w_full()
            .child(
                pressable(
                    ("item-row", key),
                    planner_core::trf!("Editar item {n}: {title}", "Edit item {n}: {title}"),
                    cx,
                )
                .aria_expanded(false)
                .absolute()
                .top_0()
                .bottom_0()
                .left(inset)
                .right(inset)
                .rounded(px(p.panel_radius()))
                .hover(|style| style.bg(p.hover))
                .on_click(cx.listener(|this, _, window, cx| this.focus_field(checks::Field::Title, window, cx))),
            )
            .child(
                div().relative().w_full().py(px(12.)).child(head).child(
                    div()
                        .mt(px(2.))
                        .pl(px(32.))
                        .pr(px(8.))
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .text_size(px(12.))
                        .line_height(px(17.))
                        .text_color(p.muted)
                        .child(summary(tr("Fim do dia", "End-of-day outcome"), &entry.item.end_state))
                        .child(summary(tr("Validação", "Validation"), &entry.item.validation)),
                ),
            )
            .into_any_element()
    }
}

impl Render for ItemEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.language != language() {
            self.language = language();
            if let Some(inputs) = self.inputs.get() {
                inputs.title.placeholder(title_placeholder(), window, cx);
                inputs.url.placeholder(url_placeholder(), window, cx);
                inputs.already_done.placeholder(already_done_placeholder(), window, cx);
                inputs.end_state.placeholder(end_state_placeholder(), window, cx);
                inputs.validation.placeholder(validation_placeholder(), window, cx);
                inputs.risk.placeholder(risk_placeholder(), window, cx);
            }
        }
        let Some(plan) = self.doc.read(cx).snapshot() else {
            return div().into_any_element();
        };
        let count = plan.entries.len();
        let Some(index) = self.doc.read(cx).position(self.id) else {
            return div().into_any_element();
        };
        let entry = &plan.entries[index];
        let open = self.is_open(cx);
        if open {
            self.compact = None;
        } else {
            let width = columns(window).main;
            let scale = window.scale_factor();
            let style = Palette::of(cx).style;
            if !self.can_reuse(entry, index, count, width, scale, style) {
                self.compact = Some(Box::new(CompactRow {
                    item: entry.item.clone(),
                    index,
                    count,
                    width,
                    scale,
                    style,
                }));
            }
        }
        let body = if open {
            self.render_fields(entry, index, count, window, cx)
        } else {
            self.render_read_row(entry, index, count, window, cx)
        };
        div()
            .id(("item", self.id.as_u64()))
            .test_support()
            .role(Role::ListItem)
            .aria_label(format!("Item {}", index + 1))
            .track_focus(&self.focus)
            .w_full()
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|_, _, window, cx| {
                    // Deferred so the click lands before the row shrinks and moves what is under it.
                    cx.defer_in(window, |this, window, cx| {
                        if this.expanded && !this.focus.contains_focused(window, cx) {
                            this.expanded = false;
                            cx.notify();
                        }
                    });
                }),
            )
            .pb(card_gap(cx))
            .child(card(cx).child(body))
            .into_any_element()
    }
}

fn set_item(doc: &mut Document, cx: &mut Context<Document>, id: RowId, change: impl FnOnce(&mut Item)) {
    doc.edit(cx, |plan| {
        if let Some(entry) = plan.entry_mut(id) {
            change(&mut entry.item);
        }
    });
}

fn minutes_text(minutes: u32) -> String {
    if minutes == 0 { String::new() } else { minutes.to_string() }
}
