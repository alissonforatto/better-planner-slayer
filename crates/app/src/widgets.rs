//! The pieces every view is built from, and the two-pane shell they sit in.

use gpui_kit::component::Icon;
use gpui_kit::component::button::{Button, ButtonCustomVariant, ButtonVariants as _};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::prelude::*;
use gpui_kit::{
    Action, AnyElement, App, Div, ElementId, FontWeight, Pixels, Role, ScrollHandle, SharedString, Stateful, TestSupportExt as _, Window,
    div, px, transparent_black,
};
use planner_core::checks::Severity;
use planner_core::i18n::tr;
use planner_core::repo::Quality;
use planner_core::settings::ThemeChoice;

use crate::theme::{Palette, Tone};

/// Tailwind default breakpoints in logical pixels of usable window width.
pub mod breakpoint {
    pub const SM: f32 = 640.;
    pub const LG: f32 = 1024.;
    pub const XL: f32 = 1280.;
    pub const XXL: f32 = 1536.;
}
const COLUMN: f32 = 1320.;

#[derive(Clone, Copy)]
pub struct Columns {
    pub wide: bool,
    /// Width available to the editor's content.
    pub main: f32,
    /// Width of the summary panel.
    pub aside: f32,
    /// Empty space on each side of the centered column.
    pub margin: f32,
}

/// GPUI includes the shadow and one-pixel border on each untiled client edge.
pub fn content_width(window: &Window) -> f32 {
    let padding = gpui_kit::component::window_paddings(window);
    let borders = match window.window_decorations() {
        gpui_kit::Decorations::Client { tiling } => (!tiling.left as u8 + !tiling.right as u8) as f32,
        _ => 0.,
    };
    f32::from(window.viewport_size().width - padding.left - padding.right) - borders
}

pub fn columns(window: &Window) -> Columns {
    let viewport = content_width(window);
    let width = viewport.min(COLUMN);
    let margin = (viewport - width) / 2.;
    if viewport >= breakpoint::LG {
        let grid = width - 24.;
        let aside = (grid * 0.34).max(360.).floor();
        Columns {
            wide: true,
            main: grid - 20. - aside,
            aside,
            margin,
        }
    } else {
        Columns {
            wide: false,
            main: viewport - 32.,
            aside: viewport - 40.,
            margin: 0.,
        }
    }
}

pub struct Panes<'a> {
    pub main: AnyElement,
    pub aside: Vec<AnyElement>,
    /// Stays in view under the summary: the Copy button.
    pub footer: Option<AnyElement>,
    pub scroll: &'a ScrollHandle,
    pub aside_scroll: &'a ScrollHandle,
    pub aside_label: &'static str,
}

/// Editor on the ground color and summary panel beside it; on narrow windows the summary follows the editor and
/// the footer stays at the bottom of the window.
pub fn panes(panes: Panes, window: &Window, cx: &App) -> AnyElement {
    let p = Palette::of(cx);
    let at = columns(window);
    let sections = panes.aside.into_iter().enumerate().map(|(i, section)| {
        div()
            .w_full()
            .flex_none()
            .py(px(if p.compact() { 9. } else { 16. }))
            .when(i > 0, |this| this.border_t_1().border_color(p.line))
            .child(section)
    });
    let summary = div()
        .id("summary")
        .role(Role::Group)
        .aria_label(panes.aside_label)
        .w_full()
        .flex()
        .flex_col()
        .px(px(20.))
        .children(sections);

    if !at.wide {
        return div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(
                        div()
                            .id("editor-scroll")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(panes.scroll)
                            .child(div().w_full().px(px(16.)).py(px(20.)).child(panes.main))
                            .child(summary.bg(p.surface).border_t_1().border_color(p.line)),
                    )
                    .vertical_scrollbar(panes.scroll),
            )
            .when_some(panes.footer, |this, footer| {
                this.child(
                    div()
                        .flex_none()
                        .w_full()
                        .px(px(16.))
                        .py(px(8.))
                        .bg(p.surface)
                        .border_t_1()
                        .border_color(p.line)
                        .child(footer),
                )
            })
            .into_any_element();
    }

    // The 20 px gap belongs to the editor's scroll area, so its scrollbar never lies over a row's buttons.
    let right = at.aside + 12. + at.margin;
    div()
        .size_full()
        .flex()
        .when(p.left_panel(), |v| v.flex_row_reverse())
        .child(
            div()
                .relative()
                .flex_1()
                .min_w_0()
                .h_full()
                .child(
                    div()
                        .id("editor-scroll")
                        .size_full()
                        .overflow_y_scroll()
                        .track_scroll(panes.scroll)
                        .child(
                            div()
                                .w_full()
                                .pl(px(if p.left_panel() { 20. } else { at.margin + 12. }))
                                .pr(px(if p.left_panel() { at.margin + 12. } else { 20. }))
                                .py(px(20.))
                                .child(panes.main),
                        ),
                )
                .vertical_scrollbar(panes.scroll),
        )
        .child(
            div()
                .flex_none()
                .h_full()
                .w(px(right))
                .py(px(if p.compact() { 8. } else { 20. }))
                .when(p.left_panel(), |v| v.pl(px(12. + at.margin)))
                .when(!p.left_panel(), |v| v.pr(px(12. + at.margin)))
                .child(
                    div()
                        .size_full()
                        .flex()
                        .flex_col()
                        .rounded(px(p.panel_radius()))
                        .bg(p.surface)
                        .border_1()
                        .border_color(if p.compact() { p.line_strong } else { p.line })
                        .when(p.raised(), |v| v.shadow_xs())
                        .overflow_hidden()
                        .child(
                            div()
                                .relative()
                                .flex_1()
                                .min_h_0()
                                .child(
                                    div()
                                        .id("aside-scroll")
                                        .size_full()
                                        .overflow_y_scroll()
                                        .track_scroll(panes.aside_scroll)
                                        .child(summary),
                                )
                                .vertical_scrollbar(panes.aside_scroll),
                        )
                        .when_some(panes.footer, |this, footer| {
                            this.child(
                                div()
                                    .flex_none()
                                    .w_full()
                                    .px(px(20.))
                                    .py(px(12.))
                                    .border_t_1()
                                    .border_color(p.line)
                                    .child(footer),
                            )
                        }),
                ),
        )
        .into_any_element()
}

pub fn icon(name: &'static str, size: f32) -> Icon {
    Icon::default().path(SharedString::from(format!("icons/{name}.svg"))).size(px(size))
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Primary,
    Secondary,
    Ghost,
    Danger,
    /// The chosen one among a group.
    Selected,
    /// Chosen, in a status color.
    Toned(Tone),
}

/// A 32 px button with no content yet. `name` is what assistive technology reads.
pub fn button(id: impl Into<ElementId>, name: impl Into<SharedString>, kind: Kind, cx: &App) -> Button {
    let p = Palette::of(cx);
    let clear = transparent_black();
    let (bg, border, fg, hover_bg, hover_fg) = match kind {
        Kind::Primary => (p.accent, p.accent, p.accent_fg, p.accent_hover, p.accent_fg),
        Kind::Secondary => (p.surface, p.control_line, p.fg, p.hover, p.fg),
        Kind::Ghost => (clear, clear, p.muted, p.hover, p.fg),
        Kind::Danger => (clear, clear, p.subtle, p.danger.soft, p.danger.fg),
        Kind::Selected => (p.accented.soft, p.accent, p.accented.fg, p.accented.soft, p.accented.fg),
        Kind::Toned(tone) => (tone.soft, tone.line, tone.fg, tone.soft, tone.fg),
    };
    Button::new(id)
        .accessibility_label(name)
        .custom(
            ButtonCustomVariant::new(cx)
                .color(border)
                .foreground(fg)
                .hover_foreground(hover_fg)
                .hover(hover_bg)
                .active(hover_bg),
        )
        .bg(bg)
        .border_1()
        .border_color(border)
        .h(px(32.))
        .px(px(12.))
}

/// The inside of a button: optional icon, then text.
pub fn label(glyph: Option<&'static str>, text: impl Into<SharedString>) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(6.))
        .text_size(px(13.))
        .line_height(px(20.))
        .font_weight(FontWeight::MEDIUM)
        .whitespace_nowrap()
        .when_some(glyph, |this, glyph| this.child(icon(glyph, 14.)))
        .child(text.into())
}

pub fn text_button(id: impl Into<ElementId>, glyph: Option<&'static str>, text: impl Into<SharedString>, kind: Kind, cx: &App) -> Button {
    let text = text.into();
    button(id, text.clone(), kind, cx).child(label(glyph, text))
}

/// A 28 px square button whose only content is an icon; the name shows as its tooltip.
pub fn icon_button(id: impl Into<ElementId>, glyph: &'static str, name: impl Into<SharedString>, kind: Kind, cx: &App) -> Button {
    let name = name.into();
    button(id, name.clone(), kind, cx)
        .w(px(28.))
        .h(px(28.))
        .px(px(0.))
        .child(icon(glyph, 16.))
        .tooltip(name)
}

pub fn with_shortcut(button: Button, text: impl Into<SharedString>, action: &dyn Action) -> Button {
    button.tooltip_with_action(text, action, None)
}

/// A clickable, focusable block the app lays out itself. Enter and Space activate it.
pub fn pressable(id: impl Into<ElementId>, name: impl Into<SharedString>, cx: &App) -> gpui_kit::base::ObservedElement<Stateful<Div>> {
    let p = Palette::of(cx);
    div()
        .id(id.into())
        .test_support()
        .role(Role::Button)
        .aria_label(name.into())
        .tab_index(0)
        .cursor_pointer()
        .rounded(px(p.radius))
        .border_2()
        .border_color(transparent_black())
        .focus_visible(move |style| style.border_color(p.focus))
}

pub fn status_tone(severity: Severity, cx: &App) -> Tone {
    let p = Palette::of(cx);
    match severity {
        Severity::Error => p.danger,
        Severity::Warn => p.warn,
    }
}

/// Severity by shape and color, never color alone.
pub fn check_icon(severity: Severity, size: f32, cx: &App) -> Icon {
    let glyph = match severity {
        Severity::Error => "x-circle",
        Severity::Warn => "alert",
    };
    icon(glyph, size).text_color(status_tone(severity, cx).fg)
}

pub fn badge(tone: Tone, glyph: Option<&'static str>, text: impl Into<SharedString>) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(4.))
        .h(px(20.))
        .px(px(8.))
        .rounded_full()
        .border_1()
        .border_color(tone.line)
        .bg(tone.soft)
        .text_color(tone.fg)
        .text_size(px(12.))
        .line_height(px(16.))
        .font_weight(FontWeight::MEDIUM)
        .whitespace_nowrap()
        .when_some(glyph, |this, glyph| this.child(icon(glyph, 12.)))
        .child(text.into())
}

pub fn quality_badge(quality: &Quality, cx: &App) -> Div {
    let p = Palette::of(cx);
    match quality {
        Quality::Strong => badge(p.ok, Some("check-circle"), tr("forte", "strong")),
        Quality::Adequate => badge(p.neutral, Some("dash-circle"), tr("adequada", "adequate")),
        Quality::Weak => badge(p.warn, Some("alert"), tr("fraca", "weak")),
        Quality::Other(other) if other.is_empty() => badge(p.neutral, None, "—"),
        Quality::Other(other) => badge(p.neutral, None, other.clone()),
    }
}

/// The zero-padded item number.
pub fn number_chip(number: usize, cx: &App) -> Div {
    let p = Palette::of(cx);
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(24.))
        .rounded(px(p.radius))
        .bg(p.accented.soft)
        .text_color(p.accented.fg)
        .font_family(crate::theme::MONO)
        .font_weight(FontWeight::BOLD)
        .text_size(px(12.))
        .child(format!("{number:02}"))
}

pub fn page_heading(tab: crate::workspace::Tab, summary: impl Into<SharedString>, window: &Window, cx: &App) -> Div {
    heading(tab.id(), tab.label(), summary, window, cx)
}

/// A page's title, its icon and the line under it.
pub fn heading(glyph: &'static str, title: &'static str, summary: impl Into<SharedString>, window: &Window, cx: &App) -> Div {
    let roomy = content_width(window) >= breakpoint::SM;
    let summary = summary.into();
    let p = Palette::of(cx);
    let marked = !p.compact() && p.style != ThemeChoice::Solarized;
    div()
        .w_full()
        .flex()
        .flex_col()
        .pt(px(if p.compact() { 0. } else { 4. }))
        .mb(px(if p.compact() { 10. } else { 18. }))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .when(marked, |v| v.child(icon(glyph, 22.).text_color(p.accented.fg)))
                .child(
                    div()
                        .text_size(px(if p.compact() {
                            20.
                        } else if !roomy {
                            22.
                        } else if p.style == ThemeChoice::Candy {
                            30.
                        } else {
                            26.
                        }))
                        .line_height(px(32.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.fg)
                        .child(p.heading(title)),
                ),
        )
        .when(!summary.is_empty(), |v| {
            v.child(
                div()
                    .id("heading-summary")
                    .test_support()
                    .role(Role::Status)
                    .aria_label(summary.clone())
                    .ml(px(if marked { 32. } else { 0. }))
                    .mt(px(2.))
                    .text_size(px(13.))
                    .line_height(px(20.))
                    .text_color(p.muted)
                    .child(summary),
            )
        })
}

/// The box around one thing: a work item, a report, a section of the editor.
pub fn card(cx: &App) -> Div {
    let p = Palette::of(cx);
    div()
        .w_full()
        .px(px(if p.compact() { 10. } else { 16. }))
        .rounded(px(p.panel_radius()))
        .border_1()
        .border_color(p.line)
        .bg(p.surface)
        .when(p.raised(), |v| v.shadow_xs())
}

/// The frame of a field that looks like plain text until it is pointed at or typed in.
pub fn quiet(focused: bool, cx: &App) -> Div {
    let p = Palette::of(cx);
    div()
        .rounded(px(p.radius))
        .border_1()
        .border_color(transparent_black())
        .when(focused, |this| this.border_color(p.focus))
        .when(!focused, |this| this.hover(|style| style.border_color(p.line_strong)))
}

/// The space between two cards.
pub fn card_gap(cx: &App) -> Pixels {
    px(if Palette::of(cx).compact() { 6. } else { 10. })
}

/// Width a card's padding and border take from its content.
pub const CARD_INSET: f32 = 34.;

/// A section heading and optional actions above the editor content.
pub fn section(title: &'static str, actions: Option<AnyElement>, cx: &App) -> Div {
    let p = Palette::of(cx);
    // Nord marks a section with a rule beside it instead of a box.
    let frame = if p.style == ThemeChoice::Nord {
        div().w_full().border_l_2().border_color(p.accent).pl(px(12.))
    } else {
        card(cx).py(px(if p.compact() { 8. } else { 14. }))
    };
    frame
        .flex()
        .flex_col()
        .when(p.style == ThemeChoice::Cyberpunk, |v| v.border_t_2().border_color(p.accent))
        .child(
            div()
                .mb(px(8.))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.))
                .child(
                    div()
                        .text_size(px(15.))
                        .line_height(px(24.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.fg)
                        .child(p.heading(title)),
                )
                .children(actions),
        )
}

/// A titled block of the summary panel.
pub fn aside_section(title: impl Into<SharedString>, extra: Option<AnyElement>, actions: Option<AnyElement>) -> Div {
    div().w_full().flex().flex_col().child(
        div()
            .mb(px(8.))
            .min_h(px(28.))
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(px(8.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(div().text_size(px(16.)).font_weight(FontWeight::SEMIBOLD).child(title.into()))
                    .children(extra),
            )
            .children(actions),
    )
}

/// A boxed message carrying a status color, announced as `text`.
pub fn notice(id: &'static str, tone: Tone, text: impl Into<SharedString>) -> gpui_kit::base::ObservedElement<Stateful<Div>> {
    let text = text.into();
    div()
        .id(id)
        .test_support()
        .role(Role::Alert)
        .aria_label(text.clone())
        .w_full()
        .flex()
        .items_start()
        .gap(px(8.))
        .p(px(8.))
        .rounded(px(6.))
        .border_1()
        .border_color(tone.line)
        .bg(tone.soft)
        .text_color(tone.fg)
        .text_size(px(12.))
        .line_height(px(17.))
        .child(div().flex_1().min_w_0().child(text))
}

pub fn skeleton(height: Pixels, cx: &App) -> Div {
    div().w_full().h(height).rounded(px(6.)).bg(Palette::of(cx).hover)
}
