//! One work item: a read row while it is clean, the fields while it is blank, failing or being edited.

use gpui_kit::component::Disableable as _;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Input, InputEvent, InputMode, Textarea, TextareaMode};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Div, Entity, FocusHandle, FontWeight, MouseButton, Role, SharedString, Subscription, TestSupportExt as _,
    WeakEntity, Window, div, px,
};
use planner_core::checks::{self, Check, Severity};
use planner_core::clock::fmt_minutes;
use planner_core::plan::{Entry, Item, RowId};

use crate::document::Document;
use crate::fields::{Field, area, digits, line};
use crate::keys::{MoveItemDown, MoveItemUp};
use crate::theme::Palette;
use crate::widgets::{
    Kind, badge, button, check_icon, columns, icon, icon_button, label, number_chip, pressable, status_tone, with_shortcut,
};
use crate::workspace::Workspace;

const TIMEBOXES: [u32; 6] = [30, 60, 90, 120, 180, 240];
/// Below this editor width the title takes a line of its own.
const ROOMY_ROW: f32 = 672.;
/// Width of the three 28 px row controls.
const CONTROLS: f32 = 84.;

pub struct ItemEditor {
    pub id: RowId,
    doc: Entity<Document>,
    workspace: WeakEntity<Workspace>,
    title: Field<TextareaMode>,
    url: Field<InputMode>,
    minutes: Field<InputMode>,
    already_done: Field<TextareaMode>,
    end_state: Field<TextareaMode>,
    validation: Field<TextareaMode>,
    risk: Field<TextareaMode>,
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
        let item = &entry.item;

        let title_state = area(&item.title, "Título da tarefa", (1, 4), window, cx);
        title_state.update(cx, |state, cx| state.set_submit_on_enter(true, cx));
        let title_doc = doc.clone();
        let title = Field::watch(title_state, window, cx, move |this: &mut Self, mut text, window, cx| {
            if text.contains(['\r', '\n']) {
                text = text.replace(['\r', '\n'], " ");
                this.title.seed(&text, window, cx);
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
            "O que já foi concluído antes de hoje",
            |item, text| item.already_done = text,
            window,
            cx,
        );
        let end_state = bind_area(
            &item.end_state,
            "O que estará pronto ao fim do dia?",
            |item, text| item.end_state = text,
            window,
            cx,
        );
        let validation = bind_area(
            &item.validation,
            "Como verificar o resultado?",
            |item, text| item.validation = text,
            window,
            cx,
        );
        let risk = bind_area(
            &item.risk,
            "O que pode impedir a entrega? Qual é o plano alternativo?",
            |item, text| item.risk = text,
            window,
            cx,
        );

        let url_state = line(&item.url, "Cole o link da tarefa ou do documento", window, cx);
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

        let focus = cx.focus_handle();
        let title_events = cx.subscribe(&title.state, |_, _, event: &InputEvent, cx| {
            if let InputEvent::PressEnter { .. } = event {
                cx.notify();
            }
        });
        let subscriptions = vec![
            title_events,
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
            cx.observe(&doc, |_, _, cx| cx.notify()),
        ];

        Self {
            id,
            doc,
            workspace,
            title,
            url,
            minutes,
            already_done,
            end_state,
            validation,
            risk,
            timebox_focus: cx.focus_handle().tab_stop(true),
            focus,
            expanded: false,
            custom_open: false,
            risk_open: false,
            _subscriptions: subscriptions,
        }
    }

    fn entry<'a>(&self, cx: &'a gpui_kit::App) -> Option<&'a Entry> {
        self.doc.read(cx).plan()?.entry(self.id)
    }

    fn is_open(&self, cx: &gpui_kit::App) -> bool {
        self.entry(cx)
            .is_some_and(|entry| self.expanded || entry.item.is_blank() || !checks::check_item(entry).is_empty())
    }

    /// Opens the row and puts the caret in one of its fields.
    pub fn focus_field(&mut self, field: checks::Field, window: &mut Window, cx: &mut Context<Self>) {
        use checks::Field as F;
        self.expanded = true;
        match field {
            F::Url => self.url.focus(window, cx),
            F::Timebox => self.timebox_focus.focus(window, cx),
            F::EndState => self.end_state.focus(window, cx),
            F::Validation => self.validation.focus(window, cx),
            F::Risk => {
                self.risk_open = true;
                self.risk.focus(window, cx);
            }
            F::Greeting | F::Title | F::Status | F::Note | F::Next | F::Learning => self.title.focus(window, cx),
        }
        cx.notify();
    }

    /// The field with the caret, to put it back after the rows are rebuilt.
    pub fn focused_field(&self, window: &Window, cx: &gpui_kit::App) -> Option<checks::Field> {
        use checks::Field as F;
        if self.title.is_focused(window, cx) {
            Some(F::Title)
        } else if self.url.is_focused(window, cx) {
            Some(F::Url)
        } else if self.end_state.is_focused(window, cx) {
            Some(F::EndState)
        } else if self.validation.is_focused(window, cx) {
            Some(F::Validation)
        } else if self.risk.is_focused(window, cx) {
            Some(F::Risk)
        } else {
            None
        }
    }

    fn set_timebox(&mut self, minutes: u32, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.id;
        self.minutes.seed(&minutes_text(minutes), window, cx);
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
            icon_button(("up", id), "arrow-up", "Subir prioridade", Kind::Ghost, cx),
            "Subir prioridade",
            &MoveItemUp,
        )
        .disabled(index == 0)
        .on_click(cx.listener(|this, _, window, cx| this.move_by(-1, window, cx)));
        let down = with_shortcut(
            icon_button(("down", id), "arrow-down", "Descer prioridade", Kind::Ghost, cx),
            "Descer prioridade",
            &MoveItemDown,
        )
        .disabled(index + 1 >= count)
        .on_click(cx.listener(|this, _, window, cx| this.move_by(1, window, cx)));
        let remove = icon_button(("remove", id), "x", "Remover item", Kind::Danger, cx).on_click(cx.listener(|this, _, _, cx| {
            let id = this.id;
            this.doc.update(cx, |doc, cx| doc.remove(cx, |plan| plan.remove_entry(id)));
        }));
        div().flex().flex_none().child(up).child(down).child(remove)
    }

    fn render_read_row(&self, entry: &Entry, index: usize, count: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = Palette::of(cx);
        let roomy = columns(window).main >= ROOMY_ROW;
        let n = index + 1;
        let key = self.id.as_u64();
        let title: SharedString = entry.item.title.trim().to_string().into();
        let url = entry.item.url.trim().to_string();
        let title_view = if url.is_empty() {
            div().min_w_0().child(title.clone()).into_any_element()
        } else {
            let open = url.clone();
            pressable(("open-link", key), format!("Abrir o link do item {n}: {title}"), cx)
                .role(Role::Link)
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
        let title_box = if roomy { div().min_w_0().truncate() } else { div().min_w_0() };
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
                    .child(title_box.child(title_view)),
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
                            .child(badge(p.ok, Some("check-circle"), "ok")),
                    )
                    .child(div().occlude().child(self.controls(index, count, cx))),
            );
        let summary = |term: &'static str, text: &str| {
            div()
                .flex()
                .gap(px(8.))
                .child(div().flex_none().w(px(68.)).text_color(p.subtle).child(term))
                .child(div().flex_1().min_w_0().truncate().child(text.replace('\n', " ")))
        };
        // The cover takes every click the title link and the controls do not.
        div()
            .relative()
            .w_full()
            .child(
                pressable(("item-row", key), format!("Editar item {n}: {title}"), cx)
                    .aria_expanded(false)
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(px(-8.))
                    .right(px(-8.))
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
                        .child(summary("Fim do dia", &entry.item.end_state))
                        .child(summary("Validação", &entry.item.validation)),
                ),
            )
            .into_any_element()
    }

    fn render_fields(&self, entry: &Entry, index: usize, count: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = Palette::of(cx);
        let at = columns(window);
        let roomy = at.main >= ROOMY_ROW;
        let indented = f32::from(window.viewport_size().width) >= 640.;
        let indent = px(if indented { 32. } else { 0. });
        let n = index + 1;
        let key = self.id.as_u64();
        let item = &entry.item;
        let pending = checks::check_item(entry);
        use checks::Field as F;
        let [title_issues, url_issues, timebox_issues, end_issues, validation_issues, risk_issues] =
            [F::Title, F::Url, F::Timebox, F::EndState, F::Validation, F::Risk].map(|field| issue_list(&pending, field, cx));
        let custom_value = item.timebox_min > 0 && !TIMEBOXES.contains(&item.timebox_min);
        let show_custom = self.custom_open || custom_value;
        let show_risk = self.risk_open || !item.risk.is_empty() || pending.iter().any(|c| c.field == Some(checks::Field::Risk));

        let verdict = if pending.is_empty() {
            (!item.is_blank()).then(|| badge(p.ok, Some("check-circle"), "ok"))
        } else {
            let worst = pending.iter().map(|c| c.severity).max().unwrap_or(Severity::Warn);
            let text = format!("{} {}", pending.len(), if pending.len() == 1 { "pendência" } else { "pendências" });
            Some(badge(status_tone(worst, cx), Some("alert"), text))
        };
        let title = div()
            .id(("item-title", key))
            .test_support()
            .flex_1()
            .min_w_0()
            .text_size(px(15.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(
                quiet(self.title.is_focused(window, cx), cx).child(
                    Textarea::new(&self.title.state)
                        .appearance(false)
                        .aria_label(format!("Título do item {n}"))
                        .text_size(px(15.))
                        .line_height(px(20.)),
                ),
            );
        let head = div()
            .w_full()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.))
            .child(number_chip(n, cx))
            .child(title)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .when(!roomy, |this| this.w_full().pl(indent).justify_between())
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .when(item.timebox_min > 0, |this| {
                                this.child(
                                    div()
                                        .text_size(px(13.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .child(fmt_minutes(item.timebox_min)),
                                )
                            })
                            .children(verdict),
                    )
                    // The controls are drawn last, over this gap, so Tab goes from the title to the fields.
                    .child(div().flex_none().w(px(CONTROLS)).h(px(28.))),
            );
        let controls = div()
            .absolute()
            .right_0()
            .top(px(if roomy { 20. } else { 60. }))
            .child(self.controls(index, count, cx));

        let link = div()
            .mt(px(4.))
            .pl(indent)
            .flex()
            .items_center()
            .gap(px(8.))
            .child(icon("link", 16.).text_color(p.subtle))
            .child(
                quiet(self.url.is_focused(window, cx), cx)
                    .id(("item-url", key))
                    .test_support()
                    .flex_1()
                    .min_w_0()
                    .child(
                        Input::new(&self.url.state)
                            .appearance(false)
                            .id(("url-input", key))
                            .aria_label(format!("Link do item {n} (ticket ou PR)"))
                            .text_size(px(13.))
                            .text_color(p.muted),
                    ),
            )
            .child(
                Checkbox::new(("carry-over", key))
                    .checked(item.carry_over)
                    .accessibility_label(format!("Item {n} é carry-over"))
                    .on_click(cx.listener(|this, checked: &bool, _, cx| {
                        let (id, checked) = (this.id, *checked);
                        this.doc
                            .update(cx, |doc, cx| set_item(doc, cx, id, |item| item.carry_over = checked));
                    }))
                    .child(div().text_size(px(12.)).text_color(p.muted).child("carry-over")),
            );

        let mut chips = div()
            .id(("timebox", key))
            .role(Role::Group)
            .aria_label(format!("Timebox do item {n}"))
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(6.));
        for (i, minutes) in TIMEBOXES.into_iter().enumerate() {
            let on = item.timebox_min == minutes;
            let text = fmt_minutes(minutes);
            chips = chips.child(
                button(
                    ("chip", key * 1000 + u64::from(minutes)),
                    text.clone(),
                    if on { Kind::Selected } else { Kind::Secondary },
                    cx,
                )
                .h(px(28.))
                .px(px(8.))
                .toggled(on)
                .when(i == 0, |this| this.track_focus(&self.timebox_focus))
                .child(label(None, text))
                .on_click(cx.listener(move |this, _, window, cx| this.set_timebox(minutes, window, cx))),
            );
        }
        chips = chips.child(
            button(
                ("chip-other", key),
                "Outro",
                if show_custom { Kind::Selected } else { Kind::Secondary },
                cx,
            )
            .h(px(28.))
            .px(px(8.))
            .toggled(show_custom)
            .disabled(custom_value)
            .child(label(None, "Outro"))
            .on_click(cx.listener(|this, _, window, cx| {
                this.custom_open = !this.custom_open;
                if this.custom_open {
                    this.minutes.focus(window, cx);
                }
                cx.notify();
            })),
        );
        if show_custom {
            chips = chips.child(
                div().id(("item-minutes", key)).test_support().w(px(80.)).child(
                    Input::new(&self.minutes.state)
                        .id(("minutes-input", key))
                        .aria_label(format!("Timebox do item {n} em minutos"))
                        .h(px(28.))
                        .text_size(px(13.)),
                ),
            );
        }

        let stacked = !indented;
        let row = |name: &'static str, hint: Option<&'static str>, control: AnyElement, issues: Option<Div>| {
            div()
                .flex()
                .when(stacked, |this| this.flex_col().gap(px(4.)))
                .when(!stacked, |this| this.gap(px(12.)))
                .child(
                    div()
                        .flex_none()
                        .when(!stacked, |this| this.w(px(if at.main >= 560. { 192. } else { 130. })).pt(px(6.)))
                        .text_size(px(12.))
                        .line_height(px(16.))
                        .text_color(p.muted)
                        .child(div().font_weight(FontWeight::MEDIUM).child(name))
                        .children(hint.map(|hint| div().text_color(p.subtle).child(hint))),
                )
                .child(div().flex_1().min_w_0().child(control).children(issues))
        };
        let text = |id: &'static str, field: &Field<TextareaMode>, name: String| {
            div()
                .id((id, key))
                .test_support()
                .w_full()
                .child(Textarea::new(&field.state).aria_label(name).text_size(px(13.)).line_height(px(20.)))
                .into_any_element()
        };

        let mut grid = div().mt(px(12.)).pl(indent).flex().flex_col().gap(px(12.)).child(row(
            "Timebox",
            None,
            chips.into_any_element(),
            timebox_issues,
        ));
        if item.carry_over {
            grid = grid.child(row(
                "Já feito",
                None,
                text("item-done", &self.already_done, format!("Já feito do item {n}")),
                None,
            ));
        }
        grid = grid
            .child(row(
                "Fim do dia",
                Some("o resultado, não a atividade"),
                text("item-end", &self.end_state, format!("Fim do dia do item {n}")),
                end_issues,
            ))
            .child(row(
                "Validação",
                Some("como alguém confere amanhã"),
                text("item-validation", &self.validation, format!("Validação do item {n}")),
                validation_issues,
            ));
        grid = if show_risk {
            grid.child(row(
                "Dependência/risco",
                Some("opcional"),
                text("item-risk", &self.risk, format!("Dependência/risco do item {n}")),
                risk_issues,
            ))
        } else {
            let add = button(("add-risk", key), "Dependência/risco", Kind::Ghost, cx)
                .h(px(28.))
                .px(px(8.))
                .child(label(Some("plus"), "Dependência/risco"))
                .on_click(cx.listener(|this, _, window, cx| this.focus_field(checks::Field::Risk, window, cx)));
            grid.child(
                div()
                    .flex()
                    .when(!stacked, |this| this.pl(px(if at.main >= 560. { 196. } else { 134. })))
                    .child(add),
            )
        };

        let note = self.workspace.upgrade().and_then(|workspace| {
            let workspace = workspace.read(cx);
            let grade = workspace.grade.result.clone()?;
            let note = grade.notes.iter().find(|(id, note)| *id == self.id && !note.ok)?.1.clone();
            let stale = self
                .doc
                .read(cx)
                .plan()
                .is_some_and(|plan| plan.grade_signature() != grade.signature);
            Some((note, stale))
        });
        let note = note.map(|(note, stale)| {
            let heading = if stale { "IA (desatualizada):" } else { "IA:" };
            let spoken = format!("{heading} {} {}", note.issues.join(" "), note.suggestion);
            div()
                .id(("ai-note", key))
                .test_support()
                .role(Role::Note)
                .aria_label(SharedString::from(spoken))
                .mt(px(12.))
                .ml(indent)
                .p(px(8.))
                .flex()
                .items_start()
                .gap(px(8.))
                .rounded(px(6.))
                .border_1()
                .border_color(p.accented.line)
                .bg(p.accented.soft)
                .text_color(p.accented.fg)
                .text_size(px(12.))
                .line_height(px(17.))
                .child(icon("sparkle", 14.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().font_weight(FontWeight::BOLD).child(heading))
                        .child(note.issues.join(" "))
                        .when(!note.suggestion.is_empty(), |this| {
                            this.child(div().mt(px(4.)).italic().child(format!("Sugestão: {}", note.suggestion)))
                        }),
                )
        });

        div()
            .relative()
            .w_full()
            .py(px(16.))
            .child(head)
            .children(title_issues.map(|list| list.pl(indent)))
            .child(link)
            .children(url_issues.map(|list| list.pl(px(if indented { 56. } else { 24. }))))
            .child(grid)
            .children(note)
            .child(controls)
            .into_any_element()
    }
}

impl Render for ItemEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::of(cx);
        let Some(plan) = self.doc.read(cx).plan() else {
            return div().into_any_element();
        };
        let count = plan.entries.len();
        let Some(index) = plan.entries.iter().position(|e| e.id == self.id) else {
            return div().into_any_element();
        };
        let entry = plan.entries[index].clone();
        let open = self.expanded || entry.item.is_blank() || !checks::check_item(&entry).is_empty();
        let body = if open {
            self.render_fields(&entry, index, count, window, cx)
        } else {
            self.render_read_row(&entry, index, count, window, cx)
        };
        div()
            .id(("item", self.id.as_u64()))
            .test_support()
            .role(Role::ListItem)
            .aria_label(format!("Item {}", index + 1))
            .track_focus(&self.focus)
            .w_full()
            .when(index > 0, |this| this.border_t_1().border_color(p.line))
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
            .child(body)
            .into_any_element()
    }
}

/// The frame of a field that looks like plain text until it is pointed at or typed in.
fn quiet(focused: bool, cx: &gpui_kit::App) -> Div {
    let p = Palette::of(cx);
    div()
        .rounded(px(6.))
        .border_1()
        .border_color(gpui_kit::transparent_black())
        .when(focused, |this| this.border_color(p.focus))
        .when(!focused, |this| this.hover(|style| style.border_color(p.line_strong)))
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

/// What is wrong with one field, listed right under it.
fn issue_list(pending: &[Check], field: checks::Field, cx: &gpui_kit::App) -> Option<Div> {
    let found: Vec<&Check> = pending.iter().filter(|c| c.field == Some(field)).collect();
    if found.is_empty() {
        return None;
    }
    Some(
        div()
            .mt(px(4.))
            .flex()
            .flex_col()
            .gap(px(2.))
            .children(found.into_iter().map(|check| {
                div()
                    .flex()
                    .items_start()
                    .gap(px(6.))
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .text_color(status_tone(check.severity, cx).fg)
                    .child(check_icon(check.severity, 14., cx))
                    .child(div().flex_1().min_w_0().child(check.text.clone()))
            })),
    )
}
