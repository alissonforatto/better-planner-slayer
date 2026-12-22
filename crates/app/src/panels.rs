//! Blocks more than one tab shows: the Copy footer, disclosures, the deadline and the bot's coaching.

use gpui_kit::component::button::Button;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Bounds, ClickEvent, Context, Div, ElementId, Entity, FontWeight, Pixels, Role, ScrollHandle, SharedString,
    TestSupportExt as _, WeakEntity, Window, div, point, px,
};
use planner_core::clock::{DeadlineState, fmt_day_short, fmt_minutes, minutes_to_deadline};
use planner_core::i18n::tr;
use planner_core::trf;

use crate::keys::CopyMessage;
use crate::theme::Palette;
use crate::widgets::{Kind, aside_section, button, icon, label, pressable, skeleton, with_shortcut};
use crate::workspace::Workspace;

/// Scrolls so that a block is at the top of its panel, unless it is already in view. `find` runs two frames
/// later, once the block has been drawn at its new size.
pub fn reveal<V: 'static>(
    window: &mut Window,
    cx: &mut Context<V>,
    find: impl FnOnce(&V, &mut Window) -> Option<(ScrollHandle, Bounds<Pixels>)> + 'static,
) {
    cx.on_next_frame(window, move |_, window, cx| {
        cx.on_next_frame(window, move |view, window, cx| {
            let Some((scroll, bounds)) = find(view, window) else { return };
            let shown = scroll.bounds();
            if bounds.top() >= shown.top() && bounds.bottom() <= shown.bottom() {
                return;
            }
            let offset = scroll.offset();
            scroll.set_offset(point(offset.x, offset.y - (bounds.top() - shown.top() - px(16.))));
            cx.notify();
        });
        cx.notify();
    });
    cx.notify();
}

/// The pinned button that copies the current tab's message, with the advice under it.
pub fn copy_footer(workspace: &WeakEntity<Workspace>, text: impl Into<SharedString>, note: impl IntoElement, cx: &App) -> AnyElement {
    let p = Palette::of(cx);
    let feedback = workspace
        .upgrade()
        .and_then(|w| w.read(cx).copy_feedback.as_ref().map(|(ok, _)| *ok));
    let (glyph, text): (Option<&'static str>, SharedString) = match feedback {
        Some(true) => (Some("check"), tr("Copiado", "Copied").into()),
        Some(false) => (Some("alert"), tr("Falhou ao copiar", "Copy failed").into()),
        None => (Some("copy"), text.into()),
    };
    let workspace = workspace.clone();
    let copy: Button = button("copy", text.clone(), Kind::Primary, cx)
        .w_full()
        .h(px(36.))
        .child(label(glyph, text));
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(
            with_shortcut(copy, tr("Copiar para o Slack", "Copy to Slack"), &CopyMessage).on_click(move |_, _, cx| {
                workspace.update(cx, |workspace, cx| workspace.copy_current(cx)).ok();
            }),
        )
        .child(div().text_size(px(12.)).line_height(px(16.)).text_color(p.muted).child(note))
        .into_any_element()
}

/// A heading that shows and hides what follows it.
pub fn disclosure(
    id: impl Into<ElementId>,
    title: impl Into<SharedString>,
    detail: Option<SharedString>,
    open: bool,
    toggle: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Div {
    let p = Palette::of(cx);
    let title = title.into();
    div().w_full().flex().child(
        pressable(id, title.clone(), cx)
            .aria_expanded(open)
            .w_full()
            .flex()
            .items_center()
            .gap(px(8.))
            .min_h(px(28.))
            .text_size(px(15.))
            .font_weight(FontWeight::SEMIBOLD)
            .hover(|style| style.text_color(p.accented.fg))
            .on_click(toggle)
            .child(icon(if open { "chevron-down" } else { "chevron-right" }, 16.).text_color(p.muted))
            .child(title)
            .children(detail.map(|detail| div().font_weight(FontWeight::NORMAL).text_color(p.muted).child(detail))),
    )
}

/// The deadline as a state, not a number: what is left and what to do about it. Today only.
pub fn deadline_block(workspace: &Workspace, cx: &App) -> Option<AnyElement> {
    if !workspace.is_today(cx) {
        return None;
    }
    let p = Palette::of(cx);
    let time = workspace.clock.time();
    let state = DeadlineState::at(time);
    let over = -minutes_to_deadline(time);
    let (title, body, tone, glyph) = if workspace.copied_today() {
        (
            tr("Plano copiado", "Plan copied").to_string(),
            tr("Cole no canal como nova mensagem.", "Paste it into the channel as a new message."),
            Some(p.ok),
            "check-circle",
        )
    } else {
        match state {
            DeadlineState::Ahead { left } => (
                trf!("Faltam {} para as 10:00", "{} until 10:00 a.m.", fmt_minutes(left)),
                tr("Poste primeiro, refine depois na thread.", "Post first, then refine in the thread."),
                None,
                "clock",
            ),
            DeadlineState::Close { left } => (
                trf!("Faltam {} para as 10:00", "{} until 10:00 a.m.", fmt_minutes(left)),
                tr(
                    "Poste o que está pronto agora e refine na thread.",
                    "Post what is ready now and refine it in the thread.",
                ),
                Some(p.warn),
                "clock",
            ),
            DeadlineState::Late { .. } => {
                let since = if (1..120).contains(&over) {
                    trf!(" há {}", " by {}", fmt_minutes(over as u32))
                } else {
                    String::new()
                };
                (
                    trf!("Passou das 10:00{since}", "Past 10:00 a.m.{since}"),
                    tr(
                        "O bot marca como atrasado. Um plano atrasado ainda vale mais que nenhum: poste agora.",
                        "The bot marks it as late. A late plan is still worth posting.",
                    ),
                    Some(p.danger),
                    "clock",
                )
            }
        }
    };
    Some(
        div()
            .id("deadline-block")
            .test_support()
            .role(Role::Group)
            .aria_label(SharedString::from(format!("{title}. {body}")))
            .w_full()
            .when_some(tone, |this, tone| {
                this.rounded(px(6.))
                    .border_1()
                    .border_color(tone.line)
                    .bg(tone.soft)
                    .px(px(12.))
                    .py(px(8.))
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .text_size(px(15.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(icon(glyph, 16.).text_color(tone.map_or(p.muted, |tone| tone.fg)))
                    .child(title),
            )
            .child(div().mt(px(4.)).text_size(px(13.)).text_color(p.muted).child(body))
            .into_any_element(),
    )
}

/// The bot's latest coaching note: from the last review that has one, else the first coaching item in its memory.
pub fn coaching<V: 'static>(
    workspace: &Entity<Workspace>,
    open: bool,
    toggle: impl Fn(&mut V, &ClickEvent, &mut Window, &mut Context<V>) + 'static,
    cx: &mut Context<V>,
) -> Option<AnyElement> {
    let p = Palette::of(cx);
    let workspace = workspace.read(cx);
    let today = workspace.clock.date();
    if let Some(error) = &workspace.context.error {
        return Some(
            div()
                .text_size(px(13.))
                .text_color(p.danger.fg)
                .child(trf!(
                    "Não foi possível ler o repositório do bot. {error}",
                    "Could not read the bot repository. {error}"
                ))
                .into_any_element(),
        );
    }
    let Some(context) = workspace.context.value.clone() else {
        return Some(
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(skeleton(px(12.), cx).w(px(96.)))
                .child(skeleton(px(40.), cx))
                .into_any_element(),
        );
    };
    let last = context.reviews.iter().rev().find(|review| !review.coaching.trim().is_empty());
    let text: SharedString = match last {
        Some(review) => review.coaching.trim().to_string(),
        None => context.memory.as_ref()?.coaching.first()?.description.trim().to_string(),
    }
    .into();
    if text.is_empty() {
        return None;
    }
    let date = last.map(|review| SharedString::from(format!("· {}", fmt_day_short(review.date, today))));
    let long = text.chars().count() > 150;
    let extra = date.map(|date| div().text_size(px(13.)).text_color(p.muted).child(date).into_any_element());
    let more = long.then(|| {
        let name = if open {
            tr("Ver menos", "Show less")
        } else {
            tr("Ver tudo", "Show all")
        };
        div().flex().child(
            pressable("coaching-more", name, cx)
                .aria_expanded(open)
                .mt(px(4.))
                .text_size(px(12.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.accented.fg)
                .child(name)
                .on_click(cx.listener(toggle)),
        )
    });
    Some(
        aside_section(tr("Coaching do bot", "Bot coaching"), extra, None)
            .child(
                div()
                    .id("coaching-text")
                    .test_support()
                    .role(Role::Note)
                    .aria_label(text.clone())
                    .text_size(px(13.))
                    .text_color(p.muted)
                    .when(!open, |this| this.line_clamp(3))
                    .child(text),
            )
            .children(more)
            .into_any_element(),
    )
}
