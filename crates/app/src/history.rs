//! What the review bot said: its ratings and coaching, and the memory it keeps about the owner.

use gpui_kit::component::Disableable as _;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Div, Entity, FontWeight, Role, ScrollHandle, SharedString, TestSupportExt as _, WeakEntity, Window, div, px,
};
use planner_core::repo::{Context as RepoContext, MemoryNote};

use crate::theme::{MONO, Palette};
use crate::widgets::{Kind, Panes, aside_section, badge, notice, page_heading, panes, quality_badge, skeleton, text_button};
use crate::workspace::{Tab, Workspace};

pub struct HistoryView {
    workspace: WeakEntity<Workspace>,
    scroll: ScrollHandle,
    aside_scroll: ScrollHandle,
}

impl HistoryView {
    pub fn new(workspace: WeakEntity<Workspace>) -> Self {
        Self {
            workspace,
            scroll: ScrollHandle::new(),
            aside_scroll: ScrollHandle::new(),
        }
    }

    fn controls(&self, workspace: &Entity<Workspace>, cx: &mut Context<Self>) -> Div {
        let p = Palette::of(cx);
        let workspace = workspace.read(cx);
        let busy = workspace.context.refreshing;
        let refreshed_at = workspace.context.refreshed_at.clone();
        let weak = self.workspace.clone();
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_end()
            .gap(px(8.))
            .children(refreshed_at.map(|time| {
                let text = SharedString::from(format!("Última atualização às {time}"));
                div()
                    .id("refreshed-at")
                    .test_support()
                    .role(Role::Status)
                    .aria_label(text.clone())
                    .text_size(px(12.))
                    .text_color(p.muted)
                    .child(text)
            }))
            .child(
                text_button(
                    "refresh",
                    None,
                    if busy { "Atualizando…" } else { "Atualizar" },
                    Kind::Secondary,
                    cx,
                )
                .h(px(28.))
                .px(px(8.))
                .disabled(busy)
                .on_click(move |_, _, cx| {
                    weak.update(cx, |workspace, cx| workspace.refresh_history(cx)).ok();
                }),
            )
    }
}

/// A single centered column, for the states with nothing to put beside it.
fn narrow(body: Vec<AnyElement>) -> AnyElement {
    div()
        .id("history-message")
        .size_full()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .items_center()
        .child(
            div()
                .w_full()
                .max_w(px(704.))
                .px(px(16.))
                .py(px(20.))
                .flex()
                .flex_col()
                .gap(px(12.))
                .children(body),
        )
        .into_any_element()
}

impl Render for HistoryView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::of(cx);
        let Some(entity) = self.workspace.upgrade() else {
            return div().into_any_element();
        };
        let state = &entity.read(cx).context;
        let (error, refresh_error, context) = (state.error.clone(), state.refresh_error.clone(), state.value.clone());
        let plans_dir = entity.read(cx).store.dir().display().to_string();
        let refresh_error = refresh_error.map(|error| notice("refresh-error", p.danger, error).into_any_element());
        if let Some(error) = error {
            let controls = self.controls(&entity, cx);
            let mut body = vec![
                notice("history-error", p.danger, error).into_any_element(),
                controls.into_any_element(),
            ];
            body.extend(refresh_error);
            return narrow(body);
        }
        let Some(context) = context else {
            return narrow(vec![
                skeleton(px(24.), cx).w(px(224.)).into_any_element(),
                skeleton(px(64.), cx).into_any_element(),
                skeleton(px(64.), cx).into_any_element(),
                skeleton(px(64.), cx).into_any_element(),
            ]);
        };
        let Some(tracked) = context.tracked.clone() else {
            return narrow(vec![
                page_heading(Tab::History, "Repositório opcional", window, cx).into_any_element(),
                div()
                    .text_size(px(13.))
                    .text_color(p.muted)
                    .child("Abra Configurações e informe a pasta do repositório de avaliações para consultar seu histórico e coaching.")
                    .into_any_element(),
            ]);
        };
        let controls = self.controls(&entity, cx);
        let on_time = context.reviews.iter().filter(|r| r.on_time == Some(true)).count();
        let summary = format!("{} avaliações do bot · {on_time} no prazo", context.reviews.len());

        let reviews = context.reviews.iter().rev().enumerate().map(|(i, review)| {
            let date = review.date.to_string();
            let name = SharedString::from(format!("Avaliação de {date}"));
            div()
                .id(("review-day", i))
                .test_support()
                .role(Role::ListItem)
                .aria_label(name)
                .w_full()
                .flex()
                .gap(px(12.))
                .py(px(12.))
                .when(i > 0, |this| this.border_t_1().border_color(p.line))
                .text_size(px(13.))
                .child(
                    div()
                        .flex_none()
                        .pt(px(2.))
                        .font_family(MONO)
                        .text_size(px(12.))
                        .text_color(p.muted)
                        .child(date),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap(px(8.))
                                .child(if review.submitted {
                                    quality_badge(&review.quality, cx)
                                } else {
                                    badge(p.danger, Some("x-circle"), "sem plano")
                                })
                                .children(review.on_time.map(|on_time| {
                                    if on_time {
                                        badge(p.ok, Some("check"), "no prazo")
                                    } else {
                                        badge(p.danger, Some("clock"), "atrasado")
                                    }
                                })),
                        )
                        .when(!review.coaching.is_empty(), |this| {
                            this.child(
                                div()
                                    .mt(px(6.))
                                    .text_size(px(12.))
                                    .line_height(px(17.))
                                    .text_color(p.muted)
                                    .child(review.coaching.clone()),
                            )
                        }),
                )
        });
        let reviews: Vec<_> = reviews.collect();

        let main = div()
            .w_full()
            .flex()
            .flex_col()
            .child(page_heading(Tab::History, summary, window, cx))
            .child(
                div()
                    .w_full()
                    .mb(px(4.))
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(px(8.))
                    .child(
                        div()
                            .text_size(px(13.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.muted)
                            .child("Últimas avaliações"),
                    )
                    .child(controls),
            )
            .children(refresh_error)
            .children(reviews)
            .into_any_element();

        let mut aside = Vec::new();
        if context.memory.is_some() {
            aside.push(memory(&context, cx));
        }
        let mut also = String::new();
        if !tracked.other_targets.is_empty() {
            also = format!("; também em {}", tracked.other_targets.join(", "));
        }
        let source = SharedString::from(format!(
            "Lido de {} (alvo {}{also}). Planos salvos em {plans_dir}. Os relatórios chegam com um dia de atraso. Use Atualizar para buscar os mais recentes.",
            tracked.repo.display(),
            tracked.target_id,
        ));
        aside.push(
            aside_section("Fonte dos dados", None, None)
                .child(
                    div()
                        .id("data-source")
                        .test_support()
                        .role(Role::Note)
                        .aria_label(source.clone())
                        .w_full()
                        .text_size(px(12.))
                        .line_height(px(17.))
                        .text_color(p.muted)
                        .child(source),
                )
                .into_any_element(),
        );

        panes(
            Panes {
                main,
                aside,
                footer: None,
                scroll: &self.scroll,
                aside_scroll: &self.aside_scroll,
                aside_label: "Memória do bot",
            },
            window,
            cx,
        )
    }
}

fn memory(context: &RepoContext, cx: &gpui_kit::App) -> AnyElement {
    let p = Palette::of(cx);
    let Some(memory) = &context.memory else {
        return div().into_any_element();
    };
    let s = &memory.stats;
    let number = |value: Option<u32>| value.map_or_else(|| "?".to_string(), |v| v.to_string());
    let stat = |value: String, name: &'static str, warn: bool| {
        div()
            .flex_1()
            .min_w_0()
            .child(
                div()
                    .text_size(px(20.))
                    .line_height(px(28.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(if warn { p.warn.fg } else { p.accented.fg })
                    .child(value),
            )
            .child(div().text_size(px(12.)).text_color(p.muted).child(name))
    };
    let list = |title: &'static str, notes: &[MemoryNote]| {
        (!notes.is_empty()).then(|| {
            div()
                .w_full()
                .mb(px(16.))
                .child(div().mb(px(4.)).text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child(title))
                .children(notes.iter().map(|note| {
                    div()
                        .flex()
                        .gap(px(6.))
                        .mb(px(4.))
                        .text_size(px(12.))
                        .line_height(px(17.))
                        .text_color(p.muted)
                        .child("•")
                        .child(div().flex_1().min_w_0().child(note.description.clone()))
                }))
        })
    };
    let predictability = s.average_predictability.clone().unwrap_or_else(|| "—".into());

    aside_section(format!("Memória do bot ({})", memory.date), None, None)
        .child(
            div()
                .mb(px(16.))
                .flex()
                .gap(px(12.))
                .child(stat(
                    format!("{}/{}", number(s.plans_submitted), number(s.plans_expected)),
                    "planos enviados",
                    false,
                ))
                .child(stat(
                    format!("{}/{}", number(s.plans_on_time), number(s.plans_submitted)),
                    "no prazo",
                    s.late_plans.is_some_and(|late| late > 0),
                ))
                .child(stat(
                    number(s.reviews_submitted),
                    "revisões",
                    s.missing_reviews
                        .zip(s.reviews_submitted)
                        .is_some_and(|(missing, sent)| missing > sent),
                )),
        )
        .child(
            div()
                .mb(px(16.))
                .text_size(px(13.))
                .text_color(p.muted)
                .child(format!("Previsibilidade média: {predictability}")),
        )
        .children(list("Coaching", &memory.coaching))
        .children(list("Itens em aberto", &memory.open_items))
        .children(list("Padrões positivos", &memory.positive))
        .children(list("Padrões de planejamento", &memory.patterns))
        .into_any_element()
}
