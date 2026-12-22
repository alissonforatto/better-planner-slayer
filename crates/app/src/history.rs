//! What the review bot said: its ratings and coaching, and the memory it keeps about the owner.

use gpui_kit::component::Disableable as _;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Div, Entity, FontWeight, Role, ScrollHandle, SharedString, TestSupportExt as _, WeakEntity, Window, div, px,
};
use planner_core::i18n::tr;
use planner_core::repo::{Context as RepoContext, MemoryNote};
use planner_core::trf;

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
                let text = SharedString::from(trf!("Última atualização às {time}", "Last refreshed at {time}"));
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
                    if busy {
                        tr("Atualizando…", "Refreshing…")
                    } else {
                        tr("Atualizar", "Refresh")
                    },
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
                page_heading(Tab::History, tr("Repositório opcional", "Optional repository"), window, cx).into_any_element(),
                div()
                    .text_size(px(13.))
                    .text_color(p.muted)
                    .child(tr(
                        "Abra Configurações e informe a pasta do repositório de avaliações para consultar seu histórico e coaching.",
                        "Open Settings and select the review repository folder to see your history and coaching.",
                    ))
                    .into_any_element(),
            ]);
        };
        let controls = self.controls(&entity, cx);
        let on_time = context.reviews.iter().filter(|r| r.on_time == Some(true)).count();
        let summary = trf!(
            "{} avaliações do bot · {on_time} no prazo",
            "{} bot reviews · {on_time} on time",
            context.reviews.len()
        );

        let reviews = context.reviews.iter().rev().enumerate().map(|(i, review)| {
            let date = review.date.to_string();
            let name = SharedString::from(trf!("Avaliação de {date}", "Review for {date}"));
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
                                    badge(p.danger, Some("x-circle"), tr("sem plano", "no plan"))
                                })
                                .children(review.on_time.map(|on_time| {
                                    if on_time {
                                        badge(p.ok, Some("check"), tr("no prazo", "on time"))
                                    } else {
                                        badge(p.danger, Some("clock"), tr("atrasado", "late"))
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
                            .child(tr("Últimas avaliações", "Latest reviews")),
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
            also = trf!("; também em {}", "; also in {}", tracked.other_targets.join(", "));
        }
        let source = SharedString::from(trf!(
            "Lido de {} (alvo {}{also}). Planos salvos em {plans_dir}. Os relatórios chegam com um dia de atraso. Use Atualizar para buscar os mais recentes.",
            "Read from {} (target {}{also}). Plans are saved in {plans_dir}. Reports arrive a day later. Select Refresh to fetch the latest reports.",
            tracked.repo.display(),
            tracked.target_id,
        ));
        aside.push(
            aside_section(tr("Fonte dos dados", "Data source"), None, None)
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
                aside_label: tr("Memória do bot", "Bot memory"),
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

    aside_section(trf!("Memória do bot ({})", "Bot memory ({})", memory.date), None, None)
        .child(
            div()
                .mb(px(16.))
                .flex()
                .gap(px(12.))
                .child(stat(
                    format!("{}/{}", number(s.plans_submitted), number(s.plans_expected)),
                    tr("planos enviados", "plans submitted"),
                    false,
                ))
                .child(stat(
                    format!("{}/{}", number(s.plans_on_time), number(s.plans_submitted)),
                    tr("no prazo", "on time"),
                    s.late_plans.is_some_and(|late| late > 0),
                ))
                .child(stat(
                    number(s.reviews_submitted),
                    tr("revisões", "reviews"),
                    s.missing_reviews
                        .zip(s.reviews_submitted)
                        .is_some_and(|(missing, sent)| missing > sent),
                )),
        )
        .child(div().mb(px(16.)).text_size(px(13.)).text_color(p.muted).child(trf!(
            "Previsibilidade média: {predictability}",
            "Average predictability: {predictability}"
        )))
        .children(list("Coaching", &memory.coaching))
        .children(list(tr("Itens em aberto", "Open items"), &memory.open_items))
        .children(list(tr("Padrões positivos", "Positive patterns"), &memory.positive))
        .children(list(tr("Padrões de planejamento", "Planning patterns"), &memory.patterns))
        .into_any_element()
}
