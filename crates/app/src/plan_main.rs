//! The plan tab's editing column.

use gpui_kit::component::Disableable as _;
use gpui_kit::component::input::{Input, Textarea};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Entity, FontWeight, Role, SharedString, TestSupportExt as _, Window, div, px};
use planner_core::clock::fmt_minutes;
use planner_core::i18n::tr;
use planner_core::plan::Meeting;
use planner_core::repo::CarrySource;

use crate::panels::disclosure;
use crate::plan::{PlanView, Target};
use crate::theme::Palette;
use crate::widgets::{Kind, button, card_gap, icon_button, label, notice, page_heading, section};
use crate::workspace::{Tab, Workspace};
use gpui_kit::component::ElementExt as _;

impl PlanView {
    pub fn render_main(&mut self, workspace: &Entity<Workspace>, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = Palette::of(cx);
        let Some(plan) = self.doc.read(cx).snapshot() else {
            return div().into_any_element();
        };
        let totals = plan.totals();
        let heading = planner_core::trf!(
            "{} de trabalho · {} em reuniões",
            "{} of work · {} in meetings",
            fmt_minutes(totals.work_min),
            fmt_minutes(totals.meeting_min)
        );

        let width = crate::widgets::columns(window).main;
        let scale = window.scale_factor();
        let grade = &workspace.read(cx).grade;
        let items = div()
            .id("items")
            .role(Role::List)
            .aria_label(tr("Itens de trabalho", "Work items"))
            .w_full()
            .flex()
            .flex_col()
            .children(self.rows.iter().enumerate().map(|(index, row)| {
                let editor = row.read(cx);
                let target = Target::Item(editor.id);
                let measured = self.placed.borrow().get(&target).copied();
                let child = if let Some(bounds) = measured
                    && grade.issue(editor.id).is_none()
                    && plan
                        .entries
                        .get(index)
                        .is_some_and(|entry| editor.can_reuse(entry, index, plan.entries.len(), width, scale, p.style))
                {
                    row.clone()
                        .cached(gpui_kit::StyleRefinement::default().w_full().h(bounds.size.height))
                        .into_any_element()
                } else {
                    row.clone().into_any_element()
                };
                div().w_full().child(child).on_prepaint(self.placed_at(target))
            }));
        let add_item = crate::widgets::with_shortcut(
            button("add-item", tr("Item de trabalho", "Work item"), Kind::Secondary, cx)
                .w_full()
                .justify_start()
                .h(px(40.))
                .border_dashed()
                .border_color(p.line_strong)
                .text_color(p.muted)
                .child(label(Some("plus"), tr("Item de trabalho", "Work item"))),
            tr("Novo item", "New item"),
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
                    let source = match carry.source {
                        CarrySource::Plan(date) => planner_core::trf!("plano de {}", "plan for {}", date),
                        CarrySource::BotMemory => tr("memória do bot", "bot memory").into(),
                    };
                    let detail = if carry.note.is_empty() {
                        source
                    } else {
                        format!("{source} · {}", carry.note)
                    };
                    let (title, url) = (carry.title.clone(), carry.url.clone());
                    let text = if used { tr("no plano", "in plan") } else { tr("adicionar", "add") };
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
                                format!(
                                    "{}: {}",
                                    if used {
                                        tr("No plano", "In plan")
                                    } else {
                                        tr("Adicionar ao plano", "Add to plan")
                                    },
                                    carry.title
                                ),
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
                section(tr("Carry-overs sugeridos", "Suggested carry-overs"), None, cx).children(rows.collect::<Vec<_>>())
            });

        let meeting_total = div()
            .text_size(px(13.))
            .text_color(p.muted)
            .child(fmt_minutes(totals.meeting_min))
            .into_any_element();
        let meetings = section(tr("Reuniões", "Meetings"), Some(meeting_total), cx)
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
                                        .aria_label(planner_core::trf!("Nome da reunião {n}", "Name of meeting {n}"))
                                        .text_size(px(13.)),
                                ),
                            )
                            .child(
                                div().id(("meeting-minutes", key)).test_support().w(px(88.)).child(
                                    Input::new(&row.minutes.state)
                                        .bg(p.field)
                                        .id(("meeting-minutes-input", key))
                                        .aria_label(planner_core::trf!("Minutos da reunião {n}", "Minutes for meeting {n}"))
                                        .text_size(px(13.)),
                                ),
                            )
                            .child(
                                icon_button(
                                    ("remove-meeting", key),
                                    "x",
                                    tr("Remover reunião", "Remove meeting"),
                                    Kind::Danger,
                                    cx,
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.doc.update(cx, |doc, cx| doc.remove(cx, |plan| plan.remove_meeting(id)))
                                })),
                            )
                    })),
            )
            .child(
                div().mt(px(8.)).flex().child(
                    button("add-meeting", tr("Reunião", "Meeting"), Kind::Ghost, cx)
                        .h(px(28.))
                        .px(px(8.))
                        .child(label(Some("plus"), tr("Reunião", "Meeting")))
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
            .aria_label(planner_core::trf!("Total do dia {}", "Daily total {}", fmt_minutes(totals.day())))
            .absolute()
            .top(px(8.))
            .right_0()
            .flex()
            .flex_col()
            .items_end()
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(p.muted)
                    .child(tr("Total do dia", "Daily total")),
            )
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
            .children(carry.map(|carry| carry.mb(card_gap(cx))))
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
                tr("Rascunho com IA", "AI draft"),
                busy.then(|| tr("gerando…", "generating…").into()),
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
                    button("undo-draft", tr("Desfazer rascunho", "Undo draft"), Kind::Ghost, cx)
                        .h(px(28.))
                        .px(px(8.))
                        .child(label(Some("undo"), tr("Desfazer", "Undo")))
                        .on_click(move |_, _, cx| {
                            weak.update(cx, |workspace, cx| workspace.undo_draft(cx)).ok();
                        }),
                )
            });
        if !open {
            return div().w_full().child(head);
        }
        let text = if busy {
            tr("Gerando…", "Generating…")
        } else if titled {
            tr("Melhorar plano", "Improve plan")
        } else {
            tr("Gerar plano", "Generate plan")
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
                            .aria_label(tr("Notas para o rascunho com IA", "Notes for the AI draft"))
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
                        .child(div().text_size(px(12.)).text_color(p.muted).child(tr(
                            "Usa a rubrica do DAY_INSTRUCTIONS.md e seu coaching recente.",
                            "Uses the rubric from DAY_INSTRUCTIONS.md and your recent coaching.",
                        ))),
                )
                .children(error.map(|error| notice("draft-error", p.danger, error)))
                .when(!changes.is_empty(), |this| {
                    this.child(
                        div()
                            .text_size(px(12.))
                            .text_color(p.muted)
                            .child(list(tr("O que mudou:", "What changed:"), &changes)),
                    )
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
                            .child(list(tr("Preciso de você para fechar:", "I need your help to finish:"), &questions)),
                    )
                }),
        )
    }
}
