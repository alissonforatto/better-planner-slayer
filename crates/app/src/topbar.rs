//! The bar across the top (brand, tabs, date, countdown, save state) and the warning strips under it.

use gpui_kit::component::Disableable as _;
use gpui_kit::component::TitleBar;
use gpui_kit::component::button::Button;
use gpui_kit::component::calendar::Calendar;
use gpui_kit::component::popover::Popover;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Decorations, Div, FocusHandle, FontWeight, KeyDownEvent, Role, SharedString, Stateful, TestSupportExt as _,
    Window, div, img, px,
};
use planner_core::clock::{DeadlineState, fmt_day_long, fmt_day_short};
use planner_core::i18n::tr;
use planner_core::settings::ThemeChoice;
use planner_core::trf;

use crate::document::SaveState;
use crate::keys::{GoToday, NextDay, OpenSettings, PreviousDay, SaveNow, TabHistory, TabPlan, TabReview, TabTodo};
use crate::theme::{Palette, Tone};
use crate::widgets::{Kind, breakpoint, columns, icon, icon_button, label, pressable, text_button, with_shortcut};
use crate::workspace::{Tab, Workspace};

/// Width of the minimize, maximize and close buttons the app draws on Linux.
const WINDOW_BUTTONS: f32 = 102.;

impl Tab {
    pub fn label(self) -> &'static str {
        match self {
            Self::Plan => tr("Planejamento", "Planning"),
            Self::Todo => tr("Tarefas", "Tasks"),
            Self::Review => tr("Atualizações", "Updates"),
            Self::History => tr("Histórico", "History"),
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Plan => "tab-plan",
            Self::Todo => "tab-todo",
            Self::Review => "tab-review",
            Self::History => "tab-history",
        }
    }
}

const TABS: [Tab; 4] = [Tab::Plan, Tab::Todo, Tab::Review, Tab::History];

impl Workspace {
    pub fn render_top_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let width = crate::widgets::content_width(window);
        let spacious = width >= breakpoint::XXL;
        // The wordmark gives way to the tabs just above the two-column breakpoint.
        let wordmark = !(breakpoint::LG..breakpoint::XL).contains(&width);
        let one_row = width >= breakpoint::LG;
        let tabs_below = !one_row;
        let split = width < breakpoint::MD;

        let brand = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(12.))
            .child(img("images/reaper.webp").size(px(if one_row { 52. } else { 44. })))
            .when(wordmark, |this| this.child(wordmark_text(cx)));
        let tabs = self.render_tabs(spacious, cx);
        let date = self.render_date(cx);
        let deadline = self.render_deadline(cx);
        let save = self.render_save_state(cx);
        let settings = self.render_settings(window, cx);

        let content = if one_row {
            div()
                .w_full()
                .h(px(67.))
                .flex()
                .items_center()
                .gap(px(if width >= breakpoint::XL { 12. } else { 6. }))
                .child(brand)
                .child(tabs)
                .child(div().flex_1())
                .child(date)
                .children(deadline)
                .child(save)
                .child(settings)
        } else {
            let first = div().w_full().flex().items_center().gap(px(8.)).child(brand);
            let first = if split {
                first.child(div().flex_1()).child(save).child(settings)
            } else {
                first
                    .child(div().flex_1())
                    .child(date)
                    .children(deadline)
                    .child(save)
                    .child(settings)
            };
            let second = split.then(|| {
                let date = self.render_date(cx);
                let deadline = self.render_deadline(cx);
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.))
                    .child(date)
                    .children(deadline)
            });
            debug_assert!(tabs_below);
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(4.))
                .py(px(8.))
                .child(first)
                .children(second)
                .child(tabs)
        };
        let height = match (one_row, split) {
            (true, _) => 68.,
            (false, false) => 108.,
            (false, true) => 148.,
        };

        // In line with the centered columns below. The window's own buttons sit left on a Mac and right elsewhere.
        let margin = columns(window).margin;
        let (left, right) = if cfg!(target_os = "macos") {
            ((margin + 12.).max(80.), margin + 12.)
        } else {
            let buttons = match window.window_decorations() {
                Decorations::Client { .. } => WINDOW_BUTTONS,
                Decorations::Server => 0.,
            };
            (margin + 12., (margin - buttons).max(0.) + 12.)
        };

        let this = cx.weak_entity();
        TitleBar::new()
            .h(px(height))
            .pl(px(left))
            .bg(Palette::of(cx).ground)
            .on_close_window(move |_, window, cx| {
                if this.update(cx, |this, cx| this.can_close(window, cx)).unwrap_or(true) {
                    window.remove_window();
                }
            })
            // Keep the header’s intrinsic width out of the title bar’s button layout.
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .overflow_hidden()
                    .child(content.absolute().top_0().left_0().pr(px(right))),
            )
            .into_any_element()
    }

    fn render_tabs(&mut self, spacious: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let p = Palette::of(cx);
        let tabs = TABS.into_iter().enumerate().map(|(i, tab)| {
            let on = self.tab == tab;
            let focus: FocusHandle = self.tab_focus[i].clone();
            pressable(tab.id(), tab.label(), cx)
                .role(Role::Tab)
                .aria_selected(on)
                .track_focus(&focus)
                .flex()
                .flex_none()
                .items_center()
                .h(px(40.))
                .px(px(if spacious { 10. } else { 6. }))
                .rounded(px(8.))
                .text_size(px(13.))
                .font_weight(FontWeight::SEMIBOLD)
                .whitespace_nowrap()
                .when(on, |this| this.bg(p.accented.soft).text_color(p.accented.fg))
                .when(!on, |this| {
                    this.text_color(p.muted).hover(|style| style.bg(p.hover).text_color(p.fg))
                })
                .on_click(cx.listener(move |this, _, window, cx| this.select_tab(tab, window, cx)))
                .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                    let to = match event.keystroke.key.as_str() {
                        "right" => (i + 1) % TABS.len(),
                        "left" => (i + TABS.len() - 1) % TABS.len(),
                        "home" => 0,
                        "end" => TABS.len() - 1,
                        _ => return,
                    };
                    cx.stop_propagation();
                    this.select_tab(TABS[to], window, cx);
                    this.tab_focus[to].focus(window, cx);
                }))
                .tooltip(move |window, cx| {
                    let action: Box<dyn gpui_kit::Action> = match tab {
                        Tab::Plan => Box::new(TabPlan),
                        Tab::Todo => Box::new(TabTodo),
                        Tab::Review => Box::new(TabReview),
                        Tab::History => Box::new(TabHistory),
                    };
                    gpui_kit::component::tooltip::Tooltip::new(tab.label())
                        .action(action.as_ref(), None)
                        .build(window, cx)
                })
                .child(tab.label())
        });
        div()
            .id("tabs")
            .role(Role::TabList)
            .aria_label(tr("Seções", "Sections"))
            .flex()
            .flex_none()
            .gap(px(4.))
            .children(tabs)
    }

    fn render_date(&mut self, cx: &mut Context<Self>) -> Div {
        let p = Palette::of(cx);
        let date = self.doc.read(cx).date();
        let is_today = self.is_today(cx);
        let short = fmt_day_short(date, self.clock.date());
        let name = trf!(
            "{}. Escolher outra data",
            "{}. Choose another date",
            fmt_day_long(date, self.clock.date())
        );
        let calendar = self.calendar.clone();
        let this = cx.weak_entity();

        let previous = with_shortcut(
            crate::widgets::button("previous-day", tr("Dia anterior", "Previous day"), Kind::Ghost, cx)
                .w(px(28.))
                .px(px(0.))
                .child(icon("chevron-left", 16.)),
            tr("Dia anterior", "Previous day"),
            &PreviousDay,
        )
        .on_click(cx.listener(|this, _, window, cx| {
            if let Ok(date) = this.doc.read(cx).date().yesterday() {
                this.go_to(date, window, cx);
            }
        }));
        let next = with_shortcut(
            crate::widgets::button("next-day", tr("Próximo dia", "Next day"), Kind::Ghost, cx)
                .w(px(28.))
                .px(px(0.))
                .child(icon("chevron-right", 16.)),
            tr("Próximo dia", "Next day"),
            &NextDay,
        )
        .on_click(cx.listener(|this, _, window, cx| {
            if let Ok(date) = this.doc.read(cx).date().tomorrow() {
                this.go_to(date, window, cx);
            }
        }));
        let today = with_shortcut(
            text_button(
                "today",
                None,
                tr("Hoje", "Today"),
                if is_today { Kind::Ghost } else { Kind::Secondary },
                cx,
            ),
            tr("Hoje", "Today"),
            &GoToday,
        )
        .h(px(28.))
        .px(px(8.))
        .on_click(cx.listener(|this, _, window, cx| this.go_to(this.clock.date(), window, cx)));

        let trigger: Button = crate::widgets::button("date", name.clone(), Kind::Ghost, cx)
            .h(px(28.))
            .px(px(8.))
            .tooltip(name)
            .child(label(None, short).text_color(if is_today { p.fg } else { p.warn.fg }));
        let picker = Popover::new("date-popover")
            .trigger(trigger)
            .open(self.calendar_open)
            .on_open_change(move |open, window, cx| {
                this.update(cx, |this, cx| this.toggle_calendar(*open, window, cx)).ok();
            })
            .content(move |_, _, _| div().id("calendar").test_support().child(Calendar::new(&calendar).border_0()));

        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.))
            .child(previous)
            .child(today)
            .child(next)
            .child(picker)
    }

    fn render_deadline(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.is_today(cx) {
            return None;
        }
        let p = Palette::of(cx);
        let state = DeadlineState::at(self.clock.time());
        let (tone, text): (Tone, SharedString) = if self.copied_today() {
            (p.ok, tr("Plano copiado", "Plan copied").into())
        } else {
            let tone = match state {
                DeadlineState::Ahead { .. } => p.neutral,
                DeadlineState::Close { .. } => p.warn,
                DeadlineState::Late { .. } => p.danger,
            };
            (tone, state.label().into())
        };
        let glyph = if self.copied_today() { "check" } else { "clock" };
        Some(
            div()
                .id("deadline")
                .test_support()
                .role(Role::Status)
                .aria_label(text.clone())
                .flex()
                .flex_none()
                .items_center()
                .gap(px(6.))
                .h(px(28.))
                .px(px(10.))
                .rounded_full()
                .border_1()
                .border_color(tone.line)
                .bg(tone.soft)
                .text_color(tone.fg)
                .text_size(px(13.))
                .font_weight(FontWeight::MEDIUM)
                .whitespace_nowrap()
                .tooltip(move |window, cx| {
                    gpui_kit::component::tooltip::Tooltip::new(tr(
                        "Prazo do plano no Slack: 10:00 (horário de Brasília)",
                        "Slack plan deadline: 10:00 a.m. Brasília time",
                    ))
                    .build(window, cx)
                })
                .child(icon(glyph, 14.))
                .child(text)
                .into_any_element(),
        )
    }

    fn render_save_state(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = Palette::of(cx);
        let (text, failed) = self.save_state_label(cx);
        let state = div()
            .id("save-state")
            .test_support()
            .role(Role::Status)
            .aria_label(text)
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .gap(px(4.))
            .line_height(px(16.))
            .text_size(px(12.))
            .text_color(if failed { p.danger.fg } else { p.subtle })
            .when(failed, |this| this.font_weight(FontWeight::MEDIUM).child(icon("alert", 14.)))
            .child(text);
        with_shortcut(
            crate::widgets::button("save-now", tr("Salvar agora", "Save now"), Kind::Ghost, cx)
                .h(px(24.))
                .px(px(6.))
                .child(state),
            tr("Salvar agora", "Save now"),
            &SaveNow,
        )
        .on_click(cx.listener(|this, _, _, cx| this.save_now(cx)))
        .into_any_element()
    }

    fn render_settings(&mut self, _: &mut Window, cx: &mut Context<Self>) -> Div {
        let (glyph, name) = match self.app_state.theme {
            ThemeChoice::System => ("half-circle", tr("Tema: do sistema", "Theme: system")),
            ThemeChoice::Light => ("sun", tr("Tema: claro", "Theme: light")),
            ThemeChoice::Dark => ("moon", tr("Tema: escuro", "Theme: dark")),
        };
        let busy = self.draft.busy || self.grade.busy || self.grade.improving;
        div()
            .flex()
            .flex_none()
            .items_center()
            .when(self.settings_error.is_none(), |this| {
                this.child(
                    with_shortcut(
                        crate::widgets::button("settings", tr("Configurações", "Settings"), Kind::Ghost, cx)
                            .w(px(28.))
                            .px(px(0.))
                            .child(icon("settings", 16.)),
                        tr("Configurações", "Settings"),
                        &OpenSettings,
                    )
                    .disabled(busy)
                    .on_click(cx.listener(|this, _, window, cx| this.open_setup(window, cx))),
                )
            })
            .child(
                icon_button("theme", glyph, name, Kind::Ghost, cx)
                    .on_click(cx.listener(|this, _, window, cx| this.cycle_theme(window, cx))),
            )
    }

    pub fn render_strips(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let p = Palette::of(cx);
        let mut strips = Vec::new();
        if let Some(error) = &self.settings_error {
            strips.push(strip("settings-error", p.danger, "alert", error.clone(), Vec::new()));
        }
        let state = self.doc.read(cx).save_state().clone();
        match state {
            SaveState::Failed(error) => {
                let retry = text_button("retry-save", None, tr("Tentar de novo", "Retry"), Kind::Secondary, cx)
                    .h(px(24.))
                    .on_click(cx.listener(|this, _, _, cx| this.save_now(cx)));
                let text = trf!(
                    "Há alterações não salvas. Mantenha o app aberto e tente novamente. {error}",
                    "There are unsaved changes. Keep the app open and try again. {error}"
                );
                strips.push(strip("save-failed", p.danger, "alert", text.into(), vec![retry]));
            }
            SaveState::Conflict => {
                let theirs = text_button(
                    "use-disk",
                    None,
                    tr("Usar a versão do disco", "Use the version on disk"),
                    Kind::Secondary,
                    cx,
                )
                .h(px(24.))
                .on_click(cx.listener(|this, _, _, cx| this.doc.update(cx, |doc, cx| doc.reload(cx))));
                let mine = text_button("keep-mine", None, tr("Manter a minha", "Keep my version"), Kind::Secondary, cx)
                    .h(px(24.))
                    .on_click(cx.listener(|this, _, _, cx| this.doc.update(cx, |doc, cx| doc.keep_mine(cx))));
                strips.push(strip(
                    "conflict",
                    p.warn,
                    "alert",
                    tr("Este plano mudou fora do app.", "This plan changed outside the app.").into(),
                    vec![theirs, mine],
                ));
            }
            SaveState::Saved | SaveState::Dirty | SaveState::Saving => {}
        }
        if !self.is_today(cx) {
            let back = text_button("back-to-today", None, tr("Voltar para hoje", "Back to today"), Kind::Secondary, cx)
                .h(px(24.))
                .on_click(cx.listener(|this, _, window, cx| this.go_to(this.clock.date(), window, cx)));
            let text = trf!(
                "Plano de {}: não é o de hoje.",
                "Plan for {}. This is a different day.",
                fmt_day_long(self.doc.read(cx).date(), self.clock.date())
            );
            strips.push(strip("not-today", p.warn, "clock", text.into(), vec![back]));
        }
        strips
    }
}

fn wordmark_text(cx: &gpui_kit::App) -> Div {
    let p = Palette::of(cx);
    div()
        .flex()
        .text_size(px(18.))
        .line_height(px(24.))
        .font_weight(FontWeight::BOLD)
        .child("PLANNER")
        .child(div().text_color(p.accented.fg).child("SLAYER"))
}

fn strip(id: &'static str, tone: Tone, glyph: &'static str, text: SharedString, buttons: Vec<Button>) -> AnyElement {
    div()
        .id(id)
        .test_support()
        .role(Role::Alert)
        .aria_label(text.clone())
        .w_full()
        .flex()
        .flex_none()
        .flex_wrap()
        .items_center()
        .justify_center()
        .gap(px(8.))
        .min_h(px(32.))
        .px(px(12.))
        .py(px(4.))
        .bg(tone.soft)
        .border_b_1()
        .border_color(tone.line)
        .text_color(tone.fg)
        .text_size(px(13.))
        .child(icon(glyph, 16.))
        .child(div().min_w_0().child(text))
        .children(buttons)
        .into_any_element()
}
