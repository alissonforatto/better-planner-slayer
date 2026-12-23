//! The plan tab's summary panel: deadline, pendências, coaching, the Slack preview and the last posted plan.

use gpui_kit::component::Disableable as _;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Entity, FontWeight, Role, SharedString, TestSupportExt as _, Window, div, px};
use planner_core::ai::GradeQuality;
use planner_core::checks::{self, Check, Severity};
use planner_core::i18n::tr;
use planner_core::message::plan_message;
use planner_core::plan::Plan;
use planner_core::repo::Quality;

use crate::panels::{coaching, copy_footer, deadline_block, disclosure};
use crate::plan::{PlanView, Target};
use crate::slack;
use crate::theme::{MONO, Palette};
use crate::widgets::{Kind, aside_section, badge, button, check_icon, icon, label, notice, pressable, quality_badge, status_tone};
use crate::workspace::Workspace;
use gpui_kit::component::ElementExt as _;

impl PlanView {
    pub fn render_summary(
        &mut self,
        workspace: &Entity<Workspace>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Vec<AnyElement>, AnyElement) {
        let p = Palette::of(cx);
        let Some(plan) = self.doc.read(cx).snapshot() else {
            return (Vec::new(), div().into_any_element());
        };
        let pending = self.doc.read(cx).checks();
        let message = plan_message(&plan);
        let count = pending.count();
        let copy_text = match count {
            0 => tr("Copiar · pronto", "Copy · ready").to_string(),
            1 => tr("Copiar · 1 pendência", "Copy · 1 issue").to_string(),
            n => planner_core::trf!("Copiar · {n} pendências", "Copy · {n} issues"),
        };
        let footer = copy_footer(
            &self.workspace,
            copy_text,
            tr(
                "Antes das 10h, cole como nova mensagem no canal.",
                "Before 10 a.m., paste as a new message in the channel.",
            ),
            cx,
        );

        let mut sections = Vec::new();
        sections.extend(deadline_block(workspace.read(cx), cx));
        sections.push(self.render_pending(workspace, &plan, &pending, cx));
        let open = self.coaching_open;
        sections.extend(coaching(
            workspace,
            open,
            |this: &mut Self, _, _, cx| {
                this.coaching_open = !this.coaching_open;
                cx.notify();
            },
            cx,
        ));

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
        let preview = slack::preview(
            &message,
            self.preview.ordered(&message, window, cx),
            tracked.map(|t| t.name.as_str()),
            &self.greeting,
            tr("Saudação", "Greeting"),
            cx,
        )
        .on_prepaint(self.placed_at(Target::Greeting));
        let mrkdwn_open = self.mrkdwn_open;
        sections.push(
            aside_section(tr("Prévia no Slack", "Slack preview"), None, channel)
                .child(preview)
                .child(div().mt(px(12.)).child(disclosure(
                    "mrkdwn",
                    tr("Texto puro (mrkdwn)", "Plain text (mrkdwn)"),
                    None,
                    mrkdwn_open,
                    cx.listener(|this, _, _, cx| {
                        this.mrkdwn_open = !this.mrkdwn_open;
                        cx.notify();
                    }),
                    cx,
                )))
                .when(mrkdwn_open, |this| {
                    let text = SharedString::from(message.mrkdwn());
                    this.child(
                        div()
                            .id("mrkdwn-text")
                            .test_support()
                            .role(Role::Code)
                            .aria_label(text.clone())
                            .mt(px(8.))
                            .p(px(8.))
                            .rounded(px(6.))
                            .bg(p.hover)
                            .font_family(MONO)
                            .text_size(px(11.))
                            .line_height(px(16.))
                            .text_color(p.muted)
                            .child(text),
                    )
                })
                .into_any_element(),
        );

        if let Some(posted) = context.as_ref().and_then(|context| context.last_posted.as_ref()) {
            let open = self.posted_open;
            sections.push(
                div()
                    .w_full()
                    .child(disclosure(
                        "posted",
                        tr("Seu último plano postado", "Your last posted plan"),
                        Some(format!("· {}", posted.at).into()),
                        open,
                        cx.listener(|this, _, _, cx| {
                            this.posted_open = !this.posted_open;
                            cx.notify();
                        }),
                        cx,
                    ))
                    .when(open, |this| {
                        this.child(
                            div()
                                .id("posted-text")
                                .test_support()
                                .role(Role::Note)
                                .aria_label(SharedString::from(posted.text.clone()))
                                .mt(px(8.))
                                .max_h(px(288.))
                                .overflow_y_scroll()
                                .p(px(8.))
                                .rounded(px(6.))
                                .bg(p.hover)
                                .text_size(px(12.))
                                .line_height(px(17.))
                                .text_color(p.muted)
                                .child(posted.text.clone()),
                        )
                    })
                    .into_any_element(),
            );
        }
        (sections, footer)
    }

    fn render_pending(
        &mut self,
        workspace: &Entity<Workspace>,
        plan: &Plan,
        pending: &checks::Pending,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = Palette::of(cx);
        let count = pending.count();
        let state = workspace.read(cx);
        let ai = state.ai_enabled();
        let (grade, busy, error) = (state.grade.result.clone(), state.grade.busy, state.grade.error.clone());

        let total = (count > 0).then(|| {
            let tone = status_tone(pending.worst().unwrap_or(Severity::Warn), cx);
            badge(tone, None, count.to_string()).into_any_element()
        });
        let weak = self.workspace.clone();
        let evaluate = ai.then(|| {
            let text = if busy {
                tr("Avaliando…", "Evaluating…")
            } else {
                tr("Avaliar com IA", "Evaluate with AI")
            };
            button("grade", text, Kind::Ghost, cx)
                .h(px(28.))
                .px(px(8.))
                .disabled(busy)
                .child(label(Some("sparkle"), text))
                .on_click(move |_, _, cx| {
                    weak.update(cx, |workspace, cx| workspace.run_grade(cx)).ok();
                })
                .into_any_element()
        });
        let line = |check: &Check, cx: &gpui_kit::App| {
            div()
                .flex()
                .items_start()
                .gap(px(8.))
                .text_size(px(13.))
                .child(div().pt(px(2.)).child(check_icon(check.severity, 16., cx)))
                .child(div().flex_1().min_w_0().child(check.text.clone()))
        };

        let mut list = div().w_full().flex().flex_col().gap(px(4.));
        for (i, check) in pending.general.iter().enumerate() {
            list = list.child(if check.field == Some(checks::Field::Greeting) {
                pressable(("pending-general", i), check.text.clone(), cx)
                    .w_full()
                    .py(px(4.))
                    .hover(|style| style.bg(p.hover))
                    .on_click(cx.listener(|this, _, window, cx| this.jump_greeting(window, cx)))
                    .child(line(check, cx))
                    .into_any_element()
            } else {
                div()
                    .id(("pending-general", i))
                    .test_support()
                    .role(Role::ListItem)
                    .aria_label(SharedString::from(check.text.clone()))
                    .py(px(6.))
                    .px(px(2.))
                    .child(line(check, cx))
                    .into_any_element()
            });
        }
        for (id, found) in &pending.items {
            let id = *id;
            let Some(index) = self.doc.read(cx).position(id) else {
                continue;
            };
            let title = plan.entries[index].item.title.trim();
            let title = if title.is_empty() { tr("Novo item", "New item") } else { title }.to_string();
            let texts: Vec<String> = found.iter().map(|c| c.text.clone()).collect();
            let name = planner_core::trf!(
                "Pendências do item {}: {title}. {}",
                "Issues for item {}: {title}. {}",
                index + 1,
                texts.join(" ")
            );
            let worst = found.iter().map(|c| c.severity).max().unwrap_or(Severity::Warn);
            let field = found.first().and_then(|c| c.field).unwrap_or(checks::Field::Title);
            list = list.child(
                pressable(("pending-item", index), name, cx)
                    .w_full()
                    .py(px(4.))
                    .hover(|style| style.bg(p.hover))
                    .on_click(cx.listener(move |this, _, window, cx| this.jump(id, field, window, cx)))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .text_size(px(13.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(check_icon(worst, 16., cx))
                            .child(div().text_color(p.muted).child((index + 1).to_string()))
                            .child(div().flex_1().min_w_0().truncate().child(title)),
                    )
                    .child(
                        div()
                            .mt(px(2.))
                            .pl(px(24.))
                            .text_size(px(12.))
                            .line_height(px(17.))
                            .text_color(p.muted)
                            .children(texts),
                    ),
            );
        }

        let body = if count == 0 {
            div()
                .id("all-clear")
                .test_support()
                .role(Role::Status)
                .aria_label(tr("Tudo certo: nenhum item com pendência.", "All clear: no items have issues."))
                .flex()
                .items_center()
                .gap(px(8.))
                .text_size(px(13.))
                .child(icon("check-circle", 16.).text_color(p.ok.fg))
                .child(tr("Tudo certo: nenhum item com pendência.", "All clear: no items have issues."))
                .into_any_element()
        } else {
            list.into_any_element()
        };

        let open = self.bot_check;
        let report = open.then(|| {
            let report = checks::bot_report(plan, pending);
            let mut panel = div()
                .id("bot-report")
                .test_support()
                .role(Role::Status)
                .aria_label(planner_core::trf!("Estimativa local: {:?}", "Local estimate: {:?}", report.quality))
                .w_full()
                .flex()
                .flex_col()
                .gap(px(6.))
                .p(px(10.))
                .mb(px(10.))
                .rounded(px(8.))
                .bg(p.field)
                .text_size(px(13.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(tr("Estimativa local", "Local estimate")),
                        )
                        .child(quality_badge(&report.quality, cx)),
                )
                .when(report.feedback.is_empty(), |el| {
                    el.child(tr(
                        "Entregas, resultados, validação e tempo definidos.",
                        "Deliverables, outcomes, validation, and time are defined.",
                    ))
                    .when(count > 0, |el| {
                        el.child(tr(
                            "Confira também os avisos abaixo antes de publicar.",
                            "Check the notices below before posting.",
                        ))
                    })
                });
            for (i, issue) in report.feedback.into_iter().enumerate() {
                let (entry, field) = (issue.entry, issue.field);
                if let Some(field) = field {
                    panel = panel.child(
                        pressable(("bot-tip", i), issue.text.clone(), cx)
                            .w_full()
                            .py(px(3.))
                            .text_color(p.accented.fg)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if let Some(id) = entry {
                                    this.jump(id, field, window, cx)
                                } else {
                                    this.jump_greeting(window, cx)
                                }
                            }))
                            .child(issue.text),
                    );
                } else {
                    panel = panel.child(issue.text);
                }
            }
            panel
                .child(div().text_color(p.muted).text_size(px(12.)).child(tr(
                    "Atualiza ao editar. O bot avalia a mensagem publicada no Slack.",
                    "Updates as you edit. The bot scores the message posted to Slack.",
                )))
                .child(improvement_actions(workspace, plan, cx))
        });
        aside_section(tr("Pendências", "Issues"), total, evaluate)
            .child(
                button(
                    "bot-check",
                    tr("Verificar plano pelos critérios do bot", "Check plan against the bot's criteria"),
                    Kind::Secondary,
                    cx,
                )
                .w_full()
                .mb(px(10.))
                .child(label(
                    Some("check-circle"),
                    if open {
                        tr("Ocultar verificação", "Hide check")
                    } else {
                        tr("Verificar plano · critérios do bot", "Check plan · bot criteria")
                    },
                ))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.bot_check = !this.bot_check;
                    cx.notify();
                })),
            )
            .children(report)
            .child(body)
            .children(error.map(|error| notice("grade-error", p.danger, error).mt(px(12.))))
            .children(grade.map(|grade| {
                let stale = self.doc.read(cx).grade_is_stale(&grade.signature);
                let quality = match grade.quality {
                    GradeQuality::Strong => Quality::Strong,
                    GradeQuality::Adequate => Quality::Adequate,
                    GradeQuality::Weak => Quality::Weak,
                };
                div()
                    .id("grade-result")
                    .test_support()
                    .role(Role::Group)
                    .aria_label(SharedString::from(planner_core::trf!(
                        "Nota prevista do bot: {}{}. {}",
                        "Predicted bot score: {}{}. {}",
                        format!("{:?}", grade.quality).to_lowercase(),
                        if stale { tr(" (desatualizada)", " (outdated)") } else { "" },
                        grade.summary
                    )))
                    .mt(px(12.))
                    .pt(px(12.))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .border_t_1()
                    .border_color(p.line)
                    .text_size(px(13.))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(p.muted)
                                    .child(tr("Nota prevista do bot:", "Predicted bot score:")),
                            )
                            .child(quality_badge(&quality, cx)),
                    )
                    .when(stale, |this| {
                        this.child(div().flex().child(badge(
                            p.warn,
                            Some("alert"),
                            tr(
                                "desatualizada: o plano mudou desde esta avaliação",
                                "outdated: the plan changed after this evaluation",
                            ),
                        )))
                    })
                    .child(grade.summary.clone())
                    .when(!grade.coaching.is_empty(), |this| {
                        this.child(
                            div()
                                .text_size(px(12.))
                                .text_color(p.muted)
                                .child(format!("Coaching: {}", grade.coaching)),
                        )
                    })
            }))
            .into_any_element()
    }
}

fn improvement_actions(workspace: &Entity<Workspace>, plan: &Plan, cx: &gpui_kit::App) -> gpui_kit::Div {
    let p = Palette::of(cx);
    let state = workspace.read(cx);
    let grade = &state.grade;
    let mut actions = div().w_full().flex().flex_col().gap(px(8.)).mt(px(4.));
    if !state.ai_enabled() {
        return actions.child(div().text_size(px(12.)).text_color(p.muted).child(tr(
            "Para sugerir ajustes com IA, escolha um assistente nas configurações.",
            "To get AI suggestions, choose an assistant in Settings.",
        )));
    }
    if let Some(proposal) = &grade.proposal {
        let current = proposal.current(plan);
        if !current {
            actions = actions.child(tr(
                "O plano mudou. Peça novas sugestões para esta versão.",
                "The plan changed. Request new suggestions for this version.",
            ));
        } else if grade.applied {
            actions = actions.child(tr(
                "Ajustes aplicados. A estimativa foi atualizada.",
                "Changes applied. The estimate has been updated.",
            ));
        } else {
            if proposal.preview.is_empty() {
                actions = actions.child(tr(
                    "Nenhum ajuste seguro com os dados atuais.",
                    "No safe changes with the current information.",
                ));
            } else {
                actions = actions.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(tr("Com os ajustes", "With changes"))
                        .child(quality_badge(&proposal.predicted, cx)),
                );
                for text in &proposal.preview {
                    actions = actions.child(div().w_full().text_color(p.fg).child(text.clone()));
                }
            }
            for question in &proposal.questions {
                actions = actions.child(div().text_color(p.warn.fg).child(question.clone()));
            }
        }
        if current && !proposal.preview.is_empty() {
            let weak = workspace.downgrade();
            let text = if grade.applied {
                tr("Desfazer ajustes", "Undo changes")
            } else {
                tr("Aplicar ajustes", "Apply changes")
            };
            actions = actions.child(
                button(
                    "apply-improvement",
                    text,
                    if grade.applied { Kind::Secondary } else { Kind::Primary },
                    cx,
                )
                .disabled(state.draft.busy)
                .child(label(None, text))
                .on_click(move |_, _, cx| {
                    weak.update(cx, |ws, cx| ws.apply_improvement(cx)).ok();
                }),
            );
        }
        let weak = workspace.downgrade();
        let text = if grade.applied {
            tr("Concluir", "Complete")
        } else {
            tr("Descartar", "Discard")
        };
        return actions.child(
            button("discard-improvement", text, Kind::Ghost, cx)
                .child(label(None, text))
                .on_click(move |_, _, cx| {
                    weak.update(cx, |ws, cx| {
                        ws.grade.proposal = None;
                        ws.grade.applied = false;
                        cx.notify();
                    })
                    .ok();
                }),
        );
    }
    let weak = workspace.downgrade();
    let text = if grade.improving {
        tr("Preparando ajustes…", "Preparing changes…")
    } else {
        tr("Melhorar plano com IA", "Improve plan with AI")
    };
    let empty = !plan.entries.iter().any(|e| e.item.is_posted());
    actions
        .children(grade.improvement_error.clone().map(|e| notice("improve-error", p.danger, e)))
        .child(
            button("improve-plan", text, Kind::Secondary, cx)
                .disabled(empty || state.draft.busy || grade.improving)
                .child(label(Some("sparkle"), text))
                .on_click(move |_, _, cx| {
                    weak.update(cx, |ws, cx| ws.improve_plan(cx)).ok();
                }),
        )
        .child(div().text_size(px(12.)).text_color(p.muted).child(if empty {
            tr("Adicione uma tarefa para receber sugestões.", "Add a task to get suggestions.").to_owned()
        } else {
            planner_core::trf!(
                "Revise as sugestões de {} antes de aplicar.",
                "Review the suggestions from {} before applying them.",
                state.settings.provider.label()
            )
        }))
}
