//! Guided onboarding and the settings page.

use gpui_kit::component::Disableable as _;
use gpui_kit::component::FocusTrapElement as _;
use gpui_kit::component::input::{Input, InputEvent, InputMode};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Div, EventEmitter, FocusHandle, FontWeight, Role, ScrollHandle, SharedString, Subscription, TestSupportExt as _,
    Window, div, hsla, img, point, px,
};
use planner_core::ai::{self, Detected};
use planner_core::i18n::{Language, language, tr};
use planner_core::settings::{Provider, Settings, Sidebar, ThemeChoice};
use planner_core::store::Store;

use crate::fields::{Field, line};
use crate::keys::Dismiss;
use crate::theme::{MONO, Palette};
use crate::widgets::{Kind, card, heading, icon, icon_button, notice, pressable, text_button};

mod steps;

pub enum SetupEvent {
    Theme(ThemeChoice, Sidebar),
    Saved(Settings),
    Closed,
}

#[derive(Clone, Copy, PartialEq)]
enum Busy {
    Detect,
    Test,
    Save,
}

pub struct SetupView {
    doc: gpui_kit::Entity<crate::document::Document>,
    task_schedule: gpui_kit::Entity<crate::schedule::Editor>,
    schedule: gpui_kit::Entity<crate::schedule::Editor>,
    store: Store,
    standard: bool,
    initial: Settings,
    theme: ThemeChoice,
    provider: Provider,
    user: Field<InputMode>,
    repo: Field<InputMode>,
    step: usize,
    detection: Option<[Detected; 3]>,
    busy: Option<Busy>,
    error: Option<SharedString>,
    verified: bool,
    help_open: bool,
    focus: FocusHandle,
    scroll: ScrollHandle,
    _enter: Vec<Subscription>,
}

impl EventEmitter<SetupEvent> for SetupView {}

impl SetupView {
    pub fn new(
        doc: gpui_kit::Entity<crate::document::Document>,
        store: Store,
        settings: Settings,
        standard: bool,
        theme: ThemeChoice,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let user = Field::watch(
            line(&settings.user, tr("Seu nome", "Your name"), window, cx),
            window,
            cx,
            |_: &mut Self, _, _, cx| cx.notify(),
        );
        let repo = Field::watch(
            line(
                &settings.repo,
                tr("Caminho da pasta de avaliações", "Path to the review folder"),
                window,
                cx,
            ),
            window,
            cx,
            |_: &mut Self, _, _, cx| cx.notify(),
        );
        let enter = [&user.state, &repo.state]
            .map(|state| {
                cx.subscribe_in(state, window, |this, _, event: &InputEvent, window, cx| {
                    if let InputEvent::PressEnter { .. } = event {
                        this.next(window, cx);
                    }
                })
            })
            .into();
        user.focus(window, cx);
        Self {
            task_schedule: cx.new(|cx| crate::schedule::Editor::tasks(doc.clone(), cx)),
            schedule: cx.new(|cx| crate::schedule::Editor::new(doc.clone(), cx)),
            doc,
            store,
            standard,
            theme,
            provider: settings.provider,
            user,
            repo,
            step: 0,
            detection: None,
            busy: None,
            error: None,
            verified: false,
            help_open: settings.provider == Provider::Anthropic,
            initial: settings,
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            _enter: enter,
        }
    }

    fn change_language(&mut self, selected: Language, window: &mut Window, cx: &mut Context<Self>) {
        if selected == language() {
            return;
        }
        if let Err(error) = self.store.save_language(selected) {
            self.error = Some(error.to_string().into());
            cx.notify();
            return;
        }
        let previous_greeting = planner_core::plan::default_greeting();
        crate::apply_language(selected);
        self.doc.update(cx, |doc, cx| doc.refresh_default_greeting(previous_greeting, cx));
        self.error = None;
        self.user.state.update(cx, |state, cx| {
            state.set_placeholder(tr("Seu nome", "Your name"), window, cx);
        });
        self.repo.state.update(cx, |state, cx| {
            state.set_placeholder(tr("Caminho da pasta de avaliações", "Path to the review folder"), window, cx);
        });
        cx.refresh_windows();
        cx.notify();
    }

    fn appearance(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let p = Palette::of(cx);
        let mut view = div().flex().flex_col().gap(px(10.));
        view = view.child(
            card(cx)
                .py(px(12.))
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(8.))
                .child(
                    div()
                        .text_size(px(13.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(tr("Painel lateral", "Sidebar")),
                )
                .child(
                    div().flex().gap(px(6.)).children(
                        [
                            (Sidebar::Theme, tr("Do tema", "Theme default"), "sidebar-theme"),
                            (Sidebar::Left, tr("Esquerda", "Left"), "sidebar-left"),
                            (Sidebar::Right, tr("Direita", "Right"), "sidebar-right"),
                        ]
                        .into_iter()
                        .map(|(side, label, id)| {
                            text_button(
                                id,
                                None,
                                label,
                                if side == p.sidebar { Kind::Selected } else { Kind::Secondary },
                                cx,
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.emit(SetupEvent::Theme(this.theme, side));
                                cx.notify();
                            }))
                        }),
                    ),
                ),
        );
        for (heading, choices) in [
            (tr("Básicos", "Basics"), &crate::theme::THEMES[..3]),
            (tr("Estilos", "Styles"), &crate::theme::THEMES[3..]),
        ] {
            view = view.child(div().mt(px(8.)).text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child(heading));
            let width = crate::widgets::content_width(window);
            let columns = if width < 580. {
                2
            } else if width < 1000. {
                3
            } else {
                4
            };
            for group in choices.chunks(columns) {
                let mut row = div().flex().gap(px(10.));
                for &(choice, title, id) in group {
                    let title = match choice {
                        ThemeChoice::System => tr("Sistema", "System"),
                        ThemeChoice::Light => tr("Claro", "Light"),
                        ThemeChoice::Dark => tr("Escuro", "Dark"),
                        ThemeChoice::Newsprint => tr("Jornal", "Newsprint"),
                        _ => title,
                    };
                    let mut sample = crate::theme::palette(choice, window.appearance());
                    sample.sidebar = p.sidebar;
                    let selected = choice == self.theme;
                    // Inside the card's 2 px border, so the picture does not poke out of its corners.
                    let preview = theme_sample(sample, px(p.panel_radius() - 2.).max(px(0.)));
                    row = row.child(
                        pressable(id, title, cx)
                            .role(Role::RadioButton)
                            .aria_selected(selected)
                            .flex_1()
                            .overflow_hidden()
                            .rounded(px(p.panel_radius()))
                            .bg(p.surface)
                            .border_color(if selected { p.focus } else { p.line })
                            .hover(move |v| v.border_color(p.focus))
                            .child(preview)
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .h(px(34.))
                                    .px(px(10.))
                                    .border_t_1()
                                    .border_color(p.line)
                                    .text_size(px(13.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(title)
                                    .when(selected, |v| v.child(icon("check", 16.).text_color(p.focus))),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.theme = choice;
                                cx.emit(SetupEvent::Theme(choice, p.sidebar));
                                cx.notify();
                            })),
                    );
                }
                for _ in group.len()..columns {
                    // Bordered like a real one, so every column keeps the same width.
                    row = row.child(div().flex_1().border_2().border_color(gpui_kit::transparent_black()));
                }
                view = view.child(row);
            }
        }
        view
    }

    fn form(&self, cx: &gpui_kit::App) -> Settings {
        Settings {
            user: self.user.state.read(cx).value().trim().to_string(),
            repo: self.repo.state.read(cx).value().trim().to_string(),
            provider: self.provider,
        }
    }

    fn unavailable(&self) -> bool {
        match (Provider::CLIS.iter().position(|cli| *cli == self.provider), self.detection) {
            (Some(at), Some(found)) => found[at] == Detected::Missing,
            _ => false,
        }
    }

    fn can_advance(&self, cx: &gpui_kit::App) -> bool {
        self.busy.is_none() && !self.form(cx).user.is_empty() && !((self.standard || self.step == 1) && self.unavailable())
    }

    fn go(&mut self, step: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.step = step;
        self.error = None;
        self.scroll.set_offset(point(px(0.), px(0.)));
        if step == 0 {
            self.user.focus(window, cx);
        } else {
            // The previous field is no longer visible.
            self.focus.focus(window, cx);
        }
        if step == 3 {
            for editor in [&self.task_schedule, &self.schedule] {
                editor.update(cx, |editor, cx| editor.list(cx));
            }
        }
        if step == 1 && self.detection.is_none() {
            self.detect(cx);
        }
        cx.notify();
    }

    fn next(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_advance(cx) {
            return;
        }
        if !self.standard && self.step < 2 {
            self.go(self.step + 1, window, cx);
            return;
        }
        let settings = self.form(cx);
        let (store, saved) = (self.store.clone(), settings.clone());
        self.busy = Some(Busy::Save);
        self.error = None;
        let task = cx.background_spawn(async move { store.save_settings(&saved) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                this.busy = None;
                match result {
                    Ok(()) => cx.emit(SetupEvent::Saved(settings)),
                    Err(error) => this.error = Some(error.to_string().into()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.step.checked_sub(1) {
            Some(step) => self.go(step, window, cx),
            None => self.close(cx),
        }
    }

    pub fn is_page(&self) -> bool {
        self.standard
    }

    /// Whether dropping the page would lose something: an edit, an open routine or work in progress.
    pub fn has_unsaved(&self, cx: &gpui_kit::App) -> bool {
        self.busy.is_some() || self.form(cx) != self.initial || self.task_schedule.read(cx).is_open() || self.schedule.read(cx).is_open()
    }

    /// Puts the caret back when the page returns to the screen.
    pub fn resume(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let error = self.error.take();
        self.go(self.step, window, cx);
        self.error = error;
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        if self.busy.is_none() {
            cx.emit(SetupEvent::Closed);
        }
    }

    fn detect(&mut self, cx: &mut Context<Self>) {
        self.busy = Some(Busy::Detect);
        self.verified = false;
        self.error = None;
        let first = self.detection.is_none();
        let task = cx.background_spawn(async { ai::detect() });
        cx.spawn(async move |this, cx| {
            let found = task.await;
            this.update(cx, |this, cx| {
                this.busy = None;
                this.detection = Some(found);
                let candidates: Vec<Provider> = Provider::CLIS
                    .into_iter()
                    .zip(found)
                    .filter(|(_, status)| matches!(status, Detected::SignedIn | Detected::Installed))
                    .map(|(cli, _)| cli)
                    .collect();
                if !this.standard && first && this.provider == Provider::None && candidates.len() == 1 {
                    this.provider = candidates[0];
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn test(&mut self, cx: &mut Context<Self>) {
        let provider = self.provider;
        self.busy = Some(Busy::Test);
        self.verified = false;
        self.error = None;
        let task = cx.background_spawn(async move { ai::test(provider) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                this.busy = None;
                match result {
                    Ok(()) => this.verified = true,
                    Err(error) => this.error = Some(error.to_string().into()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn settings_page(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let p = Palette::of(cx);
        let step = self.step;
        let at = crate::widgets::columns(window);
        // The page starts and ends where the other tabs' content does.
        let side = if at.wide { at.margin + 12. } else { 16. };
        let width = crate::widgets::content_width(window) - 2. * side;
        let rows = Rows {
            control: (width >= 720.).then(|| px((width * 0.45).min(520.))),
        };

        let sections = [
            (0, tr("Perfil", "Profile"), "settings-profile"),
            (3, tr("Rotina", "Routine"), "settings-routine"),
            (1, tr("IA", "AI"), "settings-ai"),
            (4, tr("Aparência", "Appearance"), "settings-appearance"),
        ];
        let busy = self.busy.is_some();
        // A second bar under the main one, underlined rather than filled so the two do not compete.
        let bar = div()
            .id("settings-sections")
            .role(Role::TabList)
            .aria_label(tr("Seções das configurações", "Settings sections"))
            .w_full()
            .flex_none()
            .flex()
            .gap(px(4.))
            .px(px((side - 12.).max(4.)))
            .bg(p.surface)
            .border_b_1()
            .border_color(p.line)
            .children(sections.into_iter().map(|(index, name, id)| {
                let on = step == index;
                pressable(id, name, cx)
                    .role(Role::Tab)
                    .aria_selected(on)
                    .when(!at.wide, |v| v.flex_1())
                    .child(
                        div()
                            .flex()
                            .justify_center()
                            .items_center()
                            .h(px(34.))
                            .px(px(10.))
                            .border_b_2()
                            .border_color(if on { p.accent } else { gpui_kit::transparent_black() })
                            .text_size(px(13.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(if on { p.fg } else { p.muted })
                            .child(name),
                    )
                    .hover(|style| style.bg(p.hover))
                    .when(busy, |v| v.opacity(0.55).cursor_default())
                    .when(!busy, |v| {
                        v.on_click(cx.listener(move |this, _, window, cx| this.go(index, window, cx)))
                    })
            }));

        let subtitle = match step {
            3 => tr(
                "Escolha as tarefas e reuniões que entram nos novos planos. Abra e salve cada rotina separadamente.",
                "Choose the tasks and meetings to include in new plans. Open and save each routine separately.",
            ),
            4 => tr(
                "Escolha um estilo. A mudança é salva neste computador na hora.",
                "Choose a style. Changes are saved immediately on this computer.",
            ),
            _ => "",
        };
        let body = match step {
            0 => self.profile(Some(rows), cx),
            1 => self.assistant(Some(rows), cx),
            // Tasks and meetings share the width side by side.
            3 => div()
                .flex()
                .items_start()
                .gap(px(10.))
                .when(rows.control.is_none(), |v| v.flex_col())
                .child(div().w_full().flex_1().min_w_0().child(boxed(&self.task_schedule, cx)))
                .child(div().w_full().flex_1().min_w_0().child(boxed(&self.schedule, cx))),
            _ => self.appearance(window, cx),
        };

        let content = div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(
                div()
                    .id("settings-body")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .child(
                        div()
                            .w_full()
                            .px(px(side))
                            .py(px(20.))
                            .child(heading("settings", tr("Configurações", "Settings"), subtitle, window, cx))
                            .child(body),
                    ),
            )
            .vertical_scrollbar(&self.scroll);

        let dirty = self.form(cx) != self.initial;
        let error = self.error.clone();
        let footer = (step < 2 || dirty || error.is_some()).then(|| {
            let cancel = text_button("setup-back", None, tr("Cancelar", "Cancel"), Kind::Ghost, cx)
                .h(px(36.))
                .disabled(busy)
                .on_click(cx.listener(|this, _, _, cx| this.close(cx)));
            let save = text_button(
                "setup-next",
                None,
                if self.busy == Some(Busy::Save) {
                    tr("Salvando…", "Saving…")
                } else {
                    tr("Salvar configurações", "Save settings")
                },
                Kind::Primary,
                cx,
            )
            .h(px(36.))
            .when(!at.wide, |v| v.flex_1())
            .disabled(!self.can_advance(cx))
            .on_click(cx.listener(|this, _, window, cx| this.next(window, cx)));
            div()
                .w_full()
                .flex_none()
                .flex()
                .flex_col()
                .gap(px(8.))
                .px(px(side))
                .py(px(10.))
                .bg(p.surface)
                .border_t_1()
                .border_color(p.line)
                .children(error.map(|error| notice("setup-error", p.danger, error)))
                .child(div().w_full().flex().justify_end().gap(px(8.)).child(cancel).child(save))
        });

        div()
            .id("settings-page")
            .test_support()
            .role(Role::Group)
            .aria_label(tr("Configurações", "Settings"))
            .key_context("Setup")
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &Dismiss, _, cx| this.close(cx)))
            .size_full()
            .flex()
            .flex_col()
            .child(bar)
            .child(content)
            .children(footer)
            .into_any_element()
    }
}

/// How a settings page lays out a setting: its name and help on the left and its control, this wide, on the right.
/// Without a width the control goes below.
#[derive(Clone, Copy)]
struct Rows {
    control: Option<gpui_kit::Pixels>,
}

fn setting(rows: Rows, name: Div, control: impl IntoElement) -> Div {
    let row = div().w_full().flex().py(px(16.));
    match rows.control {
        Some(width) => row
            .items_start()
            .gap(px(32.))
            // The name's first line sits level with the middle of a 32 px control.
            .child(div().flex_1().min_w_0().pt(px(5.)).child(name))
            .child(div().w(width).flex_none().child(control)),
        None => row.flex_col().gap(px(10.)).child(name).child(div().w_full().child(control)),
    }
}

/// An open routine editor draws its own box; a closed one is a plain list and gets one here.
fn boxed(editor: &gpui_kit::Entity<crate::schedule::Editor>, cx: &gpui_kit::App) -> Div {
    let frame = if editor.read(cx).is_open() {
        div().w_full()
    } else {
        card(cx).pt(px(14.)).pb(px(4.))
    };
    frame.child(editor.clone())
}

/// A small picture of the app in a theme's colors.
fn theme_sample(sample: Palette, corner: gpui_kit::Pixels) -> Div {
    let radius = px(sample.radius.min(6.));
    let line = move |width: f32| div().h(px(3.)).w(px(width)).rounded_full().bg(sample.muted.opacity(0.6));
    let block = move || {
        div()
            .rounded(radius)
            .border_1()
            .border_color(sample.line)
            .bg(sample.surface)
            .p(px(5.))
            .flex()
            .flex_col()
            .gap(px(3.))
    };
    let items = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(5.))
        .children([[58., 40.], [46., 66.]].map(|[title, text]| {
            block()
                .child(div().h(px(4.)).w(px(title)).rounded_full().bg(sample.fg))
                .child(line(text))
        }));
    let side = block()
        .w(px(52.))
        .flex_none()
        .justify_between()
        .child(div().flex().flex_col().gap(px(3.)).child(line(32.)).child(line(24.)))
        .child(div().h(px(9.)).w_full().rounded(radius).bg(sample.accent));
    div()
        .flex()
        .flex_col()
        .rounded_t(corner)
        .bg(sample.ground)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(5.))
                .h(px(16.))
                .px(px(8.))
                .rounded_t(corner)
                .bg(sample.surface)
                .border_b_1()
                .border_color(sample.line)
                .child(div().h(px(6.)).w(px(20.)).rounded(radius).bg(sample.accent))
                .child(line(16.))
                .child(line(16.)),
        )
        .child(
            div()
                .h(px(68.))
                .flex()
                .gap(px(5.))
                .p(px(7.))
                .when(sample.left_panel(), |v| v.flex_row_reverse())
                .child(items)
                .child(side),
        )
}

impl Render for SetupView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.standard {
            return self.settings_page(window, cx);
        }
        let p = Palette::of(cx);
        let step = self.step;
        let steps = [
            tr("Seu perfil", "Your profile"),
            tr("Assistente de IA", "AI assistant"),
            tr("Confirmar configuração", "Confirm settings"),
        ];
        let kicker = format!(
            "{} · {}/3",
            tr("Boas-vindas ao PLANNERSLAYER", "Welcome to PLANNERSLAYER"),
            step + 1
        );
        let body = match step {
            0 => self.profile(None, cx),
            1 => self.assistant(None, cx),
            _ => self.confirm(cx),
        };
        let back = if step > 0 {
            tr("Voltar", "Back")
        } else {
            tr("Mais tarde", "Later")
        };
        let advance = match (step, self.busy) {
            (2, Some(Busy::Save)) => tr("Salvando…", "Saving…"),
            (2, _) => tr("Salvar configurações", "Save settings"),
            _ => tr("Continuar", "Continue"),
        };
        let can_advance = self.can_advance(cx);

        let card = div()
            .id("setup")
            .test_support()
            .role(Role::Dialog)
            .aria_label(SharedString::from(format!("{kicker}: {}", steps[step])))
            .key_context("Setup")
            .track_focus(&self.focus)
            .occlude()
            .flex()
            .flex_col()
            .w_full()
            .max_w(px(544.))
            .max_h(gpui_kit::relative(1.))
            .rounded(px(p.panel_radius()))
            .border_1()
            .border_color(p.line)
            .bg(p.ground)
            .shadow_lg()
            .on_action(cx.listener(|this, _: &Dismiss, _, cx| this.close(cx)))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(12.))
                    .px(px(24.))
                    .py(px(12.))
                    .border_b_1()
                    .border_color(p.line)
                    .child(img("images/reaper.webp").size(px(44.)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(p.accented.fg)
                                    .child(kicker),
                            )
                            .child(
                                div()
                                    .text_size(px(20.))
                                    .line_height(px(28.))
                                    .font_weight(FontWeight::BOLD)
                                    .child(steps[step]),
                            ),
                    )
                    .child(
                        icon_button("close-setup", "x", tr("Fechar configurações", "Close settings"), Kind::Ghost, cx)
                            .disabled(self.busy.is_some())
                            .on_click(cx.listener(|this, _, _, cx| this.close(cx))),
                    ),
            )
            .child(
                div()
                    .id(("setup-body", step))
                    .min_h_0()
                    .overflow_y_scroll()
                    .px(px(24.))
                    .py(px(20.))
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .child(body.flex_none())
                    .children(self.error.clone().map(|error| notice("setup-error", p.danger, error))),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_between()
                    .gap(px(8.))
                    .px(px(24.))
                    .py(px(12.))
                    .border_t_1()
                    .border_color(p.line)
                    .child(
                        text_button("setup-back", None, back, Kind::Ghost, cx)
                            .disabled(self.busy.is_some())
                            .on_click(cx.listener(|this, _, window, cx| this.back(window, cx))),
                    )
                    .child(
                        text_button("setup-next", None, advance, Kind::Primary, cx)
                            .disabled(!can_advance)
                            .on_click(cx.listener(|this, _, window, cx| this.next(window, cx))),
                    ),
            )
            .focus_trap("setup-trap", &self.focus);

        div()
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .p(px(16.))
            .bg(hsla(0., 0., 0., 0.65))
            .child(card)
            .into_any_element()
    }
}
