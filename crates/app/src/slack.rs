//! The message as Slack will show it, drawn from the same [`Message`] the clipboard gets.

use planner_core::i18n::tr;
use std::ops::Range;

use gpui_kit::component::input::{Textarea, TextareaMode};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Div, FontWeight, InteractiveText, Role, SharedString, StyledText, TestSupportExt as _, TextRun, div, font, px,
};
use planner_core::message::{Block, Message, Row, Span, code_runs};

use crate::fields::Field;
use crate::theme::{MONO, Palette, SANS};

/// The preview with the editable opening line inside it, where it will appear.
pub fn preview(message: &Message, name: Option<&str>, heading: &Field<TextareaMode>, label: &'static str, cx: &App) -> Div {
    let p = Palette::of(cx);
    let name: SharedString = name.filter(|name| !name.is_empty()).unwrap_or(tr("Você", "You")).to_string().into();
    let initial: SharedString = name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default().into();
    let mut texts = 0;
    let body = div()
        .id("slack-body")
        .test_support()
        .role(Role::Document)
        .aria_label(SharedString::from(message.plain()))
        .w_full()
        .flex()
        .flex_col()
        .gap(px(6.))
        .children(message.blocks.iter().map(|block| match block {
            Block::Ordered(rows) => list(rows, true, &mut texts, cx),
            Block::Bulleted(rows) => list(rows, false, &mut texts, cx),
            Block::Paragraphs(rows) => div().w_full().children(rows.iter().map(|spans| rich(spans, &mut texts, cx))),
        }));
    div()
        .w_full()
        .flex()
        .gap(px(10.))
        .p(px(12.))
        .rounded(px(8.))
        .border_1()
        .border_color(p.line)
        .bg(p.slack.bg)
        .text_color(p.slack.fg)
        .text_size(px(15.))
        .line_height(px(21.))
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(36.))
                .rounded(px(6.))
                .bg(p.accent)
                .text_color(p.accent_fg)
                .text_size(px(14.))
                .font_weight(FontWeight::BOLD)
                .child(initial),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .gap(px(6.))
                        .text_size(px(14.))
                        .child(div().font_weight(FontWeight::BOLD).child(name))
                        .child(div().text_size(px(12.)).text_color(p.slack.muted).child(tr("agora", "now"))),
                )
                .child(
                    // Pulled out by the field's own inner padding, so the opening lines up with the message.
                    div().id("heading-field").test_support().mx(px(-10.)).mb(px(2.)).child(
                        Textarea::new(&heading.state)
                            .appearance(false)
                            .aria_label(label)
                            .text_size(px(15.))
                            .line_height(px(21.))
                            .text_color(p.slack.fg),
                    ),
                )
                .child(body),
        )
}

fn list(rows: &[Row], ordered: bool, texts: &mut usize, cx: &App) -> Div {
    let item = |marker: String, spans: &[Span], texts: &mut usize| {
        div()
            .w_full()
            .flex()
            .items_start()
            .child(div().flex_none().w(px(24.)).pr(px(6.)).flex().justify_end().child(marker))
            .child(div().flex_1().min_w_0().child(rich(spans, texts, cx)))
    };
    let mut out = div().w_full().flex().flex_col().gap(px(2.));
    for (i, row) in rows.iter().enumerate() {
        let marker = if ordered { format!("{}.", i + 1) } else { "•".into() };
        out = out.child(item(marker, &row.spans, texts));
        if !row.children.is_empty() {
            let children = row.children.iter().map(|spans| item("◦".into(), spans, texts));
            out = out.child(
                div()
                    .w_full()
                    .pl(px(24.))
                    .flex()
                    .flex_col()
                    .gap(px(1.))
                    .children(children.collect::<Vec<_>>()),
            );
        }
    }
    out
}

/// One line of the message: bold, inline code and links that open.
fn rich(spans: &[Span], texts: &mut usize, cx: &App) -> AnyElement {
    let p = Palette::of(cx);
    *texts += 1;
    let mut text = String::new();
    let mut runs = Vec::new();
    let mut links: Vec<(Range<usize>, String)> = Vec::new();
    for span in spans {
        let start = text.len();
        for (code, part) in code_runs(&span.text) {
            let mut face = font(if code { MONO } else { SANS });
            if span.bold {
                face.weight = FontWeight::BOLD;
            }
            let color = if code {
                p.slack.code
            } else if span.url.is_some() {
                p.slack.link
            } else {
                p.slack.fg
            };
            runs.push(TextRun {
                len: part.len(),
                font: face,
                color,
                background_color: code.then_some(p.slack.code_bg),
                underline: None,
                strikethrough: None,
            });
            text.push_str(part);
        }
        if let Some(url) = &span.url {
            links.push((start..text.len(), url.clone()));
        }
    }
    let styled = StyledText::new(text).with_runs(runs);
    if links.is_empty() {
        return styled.into_any_element();
    }
    let (ranges, urls): (Vec<_>, Vec<_>) = links.into_iter().unzip();
    InteractiveText::new(("slack-text", *texts), styled)
        .on_click(ranges, move |index, _, cx| cx.open_url(&urls[index]))
        .into_any_element()
}
