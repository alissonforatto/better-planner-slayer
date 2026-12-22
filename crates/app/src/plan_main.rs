//! The plan tab's editing column.

use gpui_kit::component::Disableable as _;
use gpui_kit::component::input::{Input, Textarea};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Entity, FontWeight, Role, SharedString, TestSupportExt as _, Window, div, px};
use planner_core::clock::fmt_minutes;
use planner_core::plan::Meeting;

use crate::panels::disclosure;
use crate::plan::{PlanView, placed_row};
use crate::theme::Palette;
use crate::widgets::{Kind, button, icon_button, label, notice, page_heading, section};
use crate::workspace::{Tab, Workspace};

impl PlanView {
    pub fn render_main(&mut self, workspace: &Entity<Workspace>, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = Palette::of(cx);
        let Some(plan) = self.doc.read(cx).plan().cloned() else {
            return div().into_any_element();
        };
        let totals = plan.totals();
        let heading = format!(
            "{} de trabalho · {} em reuniões",
            fmt_minutes(totals.work_min),
            fmt_minutes(totals.meeting_min)
        );

        let items = div()
            .id("items")
            .role(Role::List)
            .aria_label("Itens de trabalho")
            .w_full()
            .flex()
            .flex_col()
            .children(self.rows.clone().into_iter().map(|row| {
                let id = row.read(cx).id;
                placed_row(row, self, id)
            }));
        let add_item = crate::widgets::with_shortcut(
            button("add-item", "Item de trabalho", Kind::Secondary, cx)
                .w_full()
                .justify_start()
                .border_dashed()
                .text_color(p.muted)
                .child(label(Some("plus"), "Item de trabalho")),
            "Novo item",
            &crate::keys::NewItem,
        )
        .on_click(cx.listener(|this, _, window, cx| this.new_item(window, cx)));

        let carry = workspace
            .read(cx)
            .context
            .value
            .clone()
            .filter(|context| !context.carry.is_empty())
            .map(|context| {
                let rows = context.carry.iter().enumerate().map(|(i, carry)| {
                    let used = plan.has_title(&carry.title);
                    let detail = if carry.note.is_empty() {
                        carry.source.clone()
                    } else {
                        format!("{} · {}", carry.source, carry.note)
                    };
                    let (title, url) = (carry.title.clone(), carry.url.clone());
                    let text = if used { "no plano" } else { "adicionar" };
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .py(px(8.))
                        .when(i > 0, |this| this.border_t_1().border_color(p.line))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .truncate()
                                        .text_size(px(13.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .child(carry.title.clone()),
                                )
                                .child(div().truncate().text_size(px(12.)).text_color(p.muted).child(detail)),
                        )
                        .child(
                            button(
                                ("carry", i),
                                format!("{}: {}", if used { "No plano" } else { "Adicionar ao plano" }, carry.title),
                                Kind::Ghost,
                                cx,
                            )
                            .h(px(28.))
                            .px(px(8.))
                            .disabled(used)
                            .child(label(Some(if used { "check" } else { "plus" }), text))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.doc.update(cx, |doc, cx| {
                                    doc.edit(cx, |plan| {
                                        plan.add_carry_over(&title, &url);
                                    })
                                });
                            })),
                        )
                });
                section("Carry-overs sugeridos", None, cx).children(rows.collect::<Vec<_>>())
            });

        let meeting_total = div()
            .text_size(px(13.))
            .text_color(p.muted)
            .child(fmt_minutes(totals.meeting_min))
            .into_any_element();
        let meetings = section("Reuniões", Some(meeting_total), cx)
            .child(self.schedule.clone())
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .children(self.meetings.iter().enumerate().map(|(i, row)| {
                        let (n, id, key) = (i + 1, row.id, row.id.as_u64());
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                div().id(("meeting-name", key)).test_support().flex_1().min_w_0().child(
                                    Input::new(&row.name.state)
                                        .bg(p.field)
                                        .id(("meeting-name-input", key))
                                        .aria_label(format!("Nome da reunião {n}"))
                                        .text_size(px(13.)),
                                ),
                            )
                            .child(
                                div().id(("meeting-minutes", key)).test_support().w(px(88.)).child(
                                    Input::new(&row.minutes.state)
                                        .bg(p.field)
                                        .id(("meeting-minutes-input", key))
                                        .aria_label(format!("Minutos da reunião {n}"))
                                        .text_size(px(13.)),
                                ),
                            )
                            .child(
                                icon_button(("remove-meeting", key), "x", "Remover reunião", Kind::Danger, cx).on_click(cx.listener(
                                    move |this, _, _, cx| this.doc.update(cx, |doc, cx| doc.remove(cx, |plan| plan.remove_meeting(id))),
                                )),
                            )
                    })),
            )
            .child(
                div().mt(px(8.)).flex().child(
                    button("add-meeting", "Reunião", Kind::Ghost, cx)
                        .h(px(28.))
                        .px(px(8.))
                        .child(label(Some("plus"), "Reunião"))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.doc
                                .update(cx, |doc, cx| doc.edit(cx, |plan| plan.meetings.push(Meeting::new("", 30))));
                            cx.on_next_frame(window, |this, window, cx| {
                                if let Some(row) = this.meetings.last() {
                                    row.name.focus(window, cx);
                                }
                            });
                        })),
                ),
            );

        let total = div()
            .id("day-total")
            .test_support()
            .role(Role::Status)
            .aria_label(format!("Total do dia {}", fmt_minutes(totals.day())))
            .absolute()
            .top(px(8.))
            .right_0()
            .flex()
            .flex_col()
            .items_end()
            .child(div().text_size(px(12.)).text_color(p.muted).child("Total do dia"))
            .child(
                div()
                    .text_size(px(20.))
                    .line_height(px(24.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.accented.fg)
                    .child(fmt_minutes(totals.day())),
            );

        let draft = workspace.read(cx).ai_enabled().then(|| self.render_draft(workspace, cx));

        div()
            .w_full()
            .flex()
            .flex_col()
            .child(page_heading(Tab::Plan, heading, window, cx).relative().child(total))
            .children(draft.map(|draft| draft.mb(px(12.))))
            .child(items)
            .child(div().mt(px(4.)).mb(px(8.)).child(add_item))
            .child(self.task_schedule.clone())
            .children(carry.map(|carry| carry.mb(px(24.))))
            .child(meetings)
            .into_any_element()
    }

    fn render_draft(&mut self, workspace: &Entity<Workspace>, cx: &mut Context<Self>) -> gpui_kit::Div {
        let p = Palette::of(cx);
        let state = workspace.read(cx);
        let (busy, error, changes, questions, can_undo) = (
            state.draft.busy,
            state.draft.error.clone(),
            state.draft.changes.clone(),
            state.draft.questions.clone(),
            state.draft.backup.is_some(),
        );
        let filled = !self.notes_text(cx).is_empty() || busy || error.is_some() || can_undo;
        let open = self.draft_open.unwrap_or(filled);
        let titled = self.doc.read(cx).plan().is_some_and(|plan| plan.titled().next().is_some());
        let weak = self.workspace.clone();

        let head = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(div().flex_1().child(disclosure(
                "draft",
                "Rascunho com IA",
                busy.then(|| "gerando…".into()),
                open,
                cx.listener(move |this, _, _, cx| {
                    this.draft_open = Some(!open);
                    cx.notify();
                }),
                cx,
            )))
            .when(can_undo, |this| {
                let weak = weak.clone();
                this.child(
                    button("undo-draft", "Desfazer rascunho", Kind::Ghost, cx)
                        .h(px(28.))
                        .px(px(8.))
                        .child(label(Some("undo"), "Desfazer"))
                        .on_click(move |_, _, cx| {
                            weak.update(cx, |workspace, cx| workspace.undo_draft(cx)).ok();
                        }),
                )
            });
        if !open {
            return div().w_full().child(head);
        }
        let text = if busy {
            "Gerando…"
        } else if titled {
            "Melhorar plano"
        } else {
            "Gerar plano"
        };
        let list = |title: &'static str, items: &[SharedString]| {
            div()
                .child(div().font_weight(FontWeight::BOLD).child(title))
                .children(items.iter().map(|item| {
                    div()
                        .flex()
                        .gap(px(6.))
                        .child("•")
                        .child(div().flex_1().min_w_0().child(item.clone()))
                }))
        };
        div().w_full().child(head).child(
            div()
                .mt(px(8.))
                .pl(px(24.))
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(
                    div().id("draft-notes").test_support().child(
                        Textarea::new(&self.notes.state)
                            .bg(p.field)
                            .aria_label("Notas para o rascunho com IA")
                            .text_size(px(13.))
                            .line_height(px(20.)),
                    ),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(12.))
                        .child(
                            button("run-draft", text, Kind::Primary, cx)
                                .disabled(busy || state.grade.improving)
                                .child(label(Some("sparkle"), text))
                                .on_click(move |_, _, cx| {
                                    weak.update(cx, |workspace, cx| workspace.run_draft(cx)).ok();
                                }),
                        )
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(p.muted)
                                .child("Usa a rubrica do DAY_INSTRUCTIONS.md e seu coaching recente."),
                        ),
                )
                .children(error.map(|error| notice("draft-error", p.danger, error)))
                .when(!changes.is_empty(), |this| {
                    this.child(div().text_size(px(12.)).text_color(p.muted).child(list("O que mudou:", &changes)))
                })
                .when(!questions.is_empty(), |this| {
                    this.child(
                        div()
                            .p(px(8.))
                            .rounded(px(6.))
                            .border_1()
                            .border_color(p.warn.line)
                            .bg(p.warn.soft)
                            .text_color(p.warn.fg)
                            .text_size(px(12.))
                            .child(list("Preciso de você para fechar:", &questions)),
                    )
                }),
        )
    }
}
