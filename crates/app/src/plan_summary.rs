//! The plan tab's summary panel: deadline, pendências, coaching, the Slack preview and the last posted plan.

use gpui_kit::component::Disableable as _;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Entity, FontWeight, Role, SharedString, TestSupportExt as _, Window, div, px};
use planner_core::ai::GradeQuality;
use planner_core::checks::{self, Check, Severity, check_plan};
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
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Vec<AnyElement>, AnyElement) {
        let p = Palette::of(cx);
        let Some(plan) = self.doc.read(cx).plan().cloned() else {
            return (Vec::new(), div().into_any_element());
        };
        let pending = check_plan(&plan);
        let message = plan_message(&plan);
        let count = pending.count();
        let copy_text = match count {
            0 => "Copiar · pronto".to_string(),
            1 => "Copiar · 1 pendência".to_string(),
            n => format!("Copiar · {n} pendências"),
        };
        let footer = copy_footer(&self.workspace, copy_text, "Antes das 10h, cole como nova mensagem no canal.", cx);

        let mut sections = Vec::new();
        sections.extend(deadline_block(workspace.read(cx), cx));
        sections.push(self.render_pending(workspace, &plan, cx));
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
        let preview = slack::preview(&message, tracked.map(|t| t.name.as_str()), &self.greeting, "Saudação", cx)
            .on_prepaint(self.placed_at(Target::Greeting));
        let mrkdwn_open = self.mrkdwn_open;
        sections.push(
            aside_section("Prévia no Slack", None, channel)
                .child(preview)
                .child(div().mt(px(12.)).child(disclosure(
                    "mrkdwn",
                    "Texto puro (mrkdwn)",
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
                        "Seu último plano postado",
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

    fn render_pending(&mut self, workspace: &Entity<Workspace>, plan: &Plan, cx: &mut Context<Self>) -> AnyElement {
        let p = Palette::of(cx);
        let pending = check_plan(plan);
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
            let text = if busy { "Avaliando…" } else { "Avaliar com IA" };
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
            let Some(index) = plan.entries.iter().position(|e| e.id == id) else {
                continue;
            };
            let title = plan.entries[index].item.title.trim();
            let title = if title.is_empty() { "Novo item" } else { title }.to_string();
            let texts: Vec<String> = found.iter().map(|c| c.text.clone()).collect();
            let name = format!("Pendências do item {}: {title}. {}", index + 1, texts.join(" "));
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
                .aria_label("Tudo certo: nenhum item com pendência.")
                .flex()
                .items_center()
                .gap(px(8.))
                .text_size(px(13.))
                .child(icon("check-circle", 16.).text_color(p.ok.fg))
                .child("Tudo certo: nenhum item com pendência.")
                .into_any_element()
        } else {
            list.into_any_element()
        };

        let open = self.bot_check;
        let report = open.then(|| {
            let report = checks::bot_report(plan, &pending);
            let mut panel = div()
                .id("bot-report")
                .test_support()
                .role(Role::Status)
                .aria_label(format!("Estimativa local: {:?}", report.quality))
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
                        .child(div().font_weight(FontWeight::SEMIBOLD).child("Estimativa local"))
                        .child(quality_badge(&report.quality, cx)),
                )
                .when(report.feedback.is_empty(), |el| {
                    el.child("Entregas, resultados, validação e tempo definidos.")
                        .when(count > 0, |el| el.child("Confira também os avisos abaixo antes de publicar."))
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
                .child(
                    div()
                        .text_color(p.muted)
                        .text_size(px(12.))
                        .child("Atualiza ao editar. O bot avalia a mensagem publicada no Slack."),
                )
                .child(improvement_actions(workspace, plan, cx))
        });
        aside_section("Pendências", total, evaluate)
            .child(
                button("bot-check", "Verificar plano pelos critérios do bot", Kind::Secondary, cx)
                    .w_full()
                    .mb(px(10.))
                    .child(label(
                        Some("check-circle"),
                        if open {
                            "Ocultar verificação"
                        } else {
                            "Verificar plano · critérios do bot"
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
                let stale = grade.signature != plan.grade_signature();
                let quality = match grade.quality {
                    GradeQuality::Strong => Quality::Strong,
                    GradeQuality::Adequate => Quality::Adequate,
                    GradeQuality::Weak => Quality::Weak,
                };
                div()
                    .id("grade-result")
                    .test_support()
                    .role(Role::Group)
                    .aria_label(SharedString::from(format!(
                        "Nota prevista do bot: {}{}. {}",
                        format!("{:?}", grade.quality).to_lowercase(),
                        if stale { " (desatualizada)" } else { "" },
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
                            .child(div().text_size(px(12.)).text_color(p.muted).child("Nota prevista do bot:"))
                            .child(quality_badge(&quality, cx)),
                    )
                    .when(stale, |this| {
                        this.child(
                            div()
                                .flex()
                                .child(badge(p.warn, Some("alert"), "desatualizada: o plano mudou desde esta avaliação")),
                        )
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
        return actions.child(
            div()
                .text_size(px(12.))
                .text_color(p.muted)
                .child("Para sugerir ajustes com IA, escolha um assistente nas configurações."),
        );
    }
    if let Some(proposal) = &grade.proposal {
        let current = proposal.current(plan);
        if !current {
            actions = actions.child("O plano mudou. Peça novas sugestões para esta versão.");
        } else if grade.applied {
            actions = actions.child("Ajustes aplicados. A estimativa foi atualizada.");
        } else {
            if proposal.preview.is_empty() {
                actions = actions.child("Nenhum ajuste seguro com os dados atuais.");
            } else {
                actions = actions.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child("Com os ajustes")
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
            let text = if grade.applied { "Desfazer ajustes" } else { "Aplicar ajustes" };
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
        let text = if grade.applied { "Concluir" } else { "Descartar" };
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
        "Preparando ajustes…"
    } else {
        "Melhorar plano com IA"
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
            "Adicione uma tarefa para receber sugestões.".to_owned()
        } else {
            format!("Revise as sugestões de {} antes de aplicar.", state.settings.provider.label())
        }))
}
