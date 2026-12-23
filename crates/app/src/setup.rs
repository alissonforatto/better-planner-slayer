//! Guided onboarding and the settings page.

use gpui_kit::component::Disableable as _;
use gpui_kit::component::FocusTrapElement as _;
use gpui_kit::component::input::{Input, InputEvent, InputMode};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Div, EventEmitter, FocusHandle, FontWeight, Role, SharedString, Subscription, TestSupportExt as _, Window, div,
    hsla, img, px,
};
use planner_core::ai::{self, Detected};
use planner_core::i18n::{Language, language, tr};
use planner_core::settings::{Provider, Settings, Sidebar, ThemeChoice};
use planner_core::store::Store;

use crate::fields::{Field, line};
use crate::keys::Dismiss;
use crate::theme::{MONO, Palette};
use crate::widgets::{Kind, icon_button, notice, pressable, text_button};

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
        let mut view = div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(div().text_size(px(13.)).text_color(p.muted).child(tr(
                "Escolha um estilo. A mudança é salva neste computador na hora.",
                "Choose a style. Changes are saved immediately on this computer.",
            )));
        view = view
            .child(div().font_weight(FontWeight::SEMIBOLD).child(tr("Painel lateral", "Sidebar")))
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
                        .flex_1()
                        .px(px(4.))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.emit(SetupEvent::Theme(this.theme, side));
                            cx.notify();
                        }))
                    }),
                ),
            );
        for (heading, choices) in [
            (tr("Básicos", "Basics"), &crate::theme::THEMES[..3]),
            (tr("Estilos", "Styles"), &crate::theme::THEMES[3..]),
        ] {
            view = view.child(div().font_weight(FontWeight::SEMIBOLD).child(heading));
            let columns = if crate::widgets::content_width(window) < 580. { 2 } else { 3 };
            for group in choices.chunks(columns) {
                let mut row = div().flex().gap(px(8.));
                for &(choice, title, id) in group {
                    let title = match choice {
                        ThemeChoice::System => tr("Sistema", "System"),
                        ThemeChoice::Light => tr("Claro", "Light"),
                        ThemeChoice::Dark => tr("Escuro", "Dark"),
                        _ => title,
                    };
                    let mut sample = crate::theme::palette(choice, window.appearance());
                    sample.sidebar = p.sidebar;
                    let selected = choice == self.theme;
                    let preview = div()
                        .h(px(44.))
                        .flex()
                        .p(px(5.))
                        .gap(px(5.))
                        .bg(sample.ground)
                        .when(sample.left_panel(), |v| v.flex_row_reverse())
                        .child(
                            div()
                                .flex_1()
                                .flex()
                                .flex_col()
                                .gap(px(4.))
                                .child(div().w(px(42.)).h(px(6.)).bg(sample.accent).rounded(px(sample.radius)))
                                .children([54., 38., 48.].map(|w| div().h(px(3.)).w(px(w)).bg(sample.muted))),
                        )
                        .child(
                            div()
                                .w(px(35.))
                                .bg(sample.surface)
                                .rounded(px(sample.radius / 2.))
                                .border_1()
                                .border_color(sample.line),
                        );
                    row = row.child(
                        pressable(id, title, cx)
                            .role(Role::RadioButton)
                            .aria_selected(selected)
                            .flex_1()
                            .overflow_hidden()
                            .border_color(if selected { p.focus } else { p.line })
                            .hover(move |v| v.border_color(p.focus))
                            .child(preview)
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .px(px(6.))
                                    .py(px(4.))
                                    .text_size(px(12.))
                                    .child(title)
                                    .when(selected, |v| v.child(crate::widgets::icon("check", 14.).text_color(p.focus))),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.theme = choice;
                                cx.emit(SetupEvent::Theme(choice, p.sidebar));
                                cx.notify();
                            })),
                    );
                }
                for _ in group.len()..columns {
                    row = row.child(div().flex_1());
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
        if step == 0 {
            self.user.focus(window, cx);
        } else {
            // The previous field is no longer visible.
            self.focus.focus(window, cx);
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
        let wide = crate::widgets::content_width(window) >= 840.;
        let sections = [
            (0, tr("Perfil", "Profile"), "settings-profile", "settings"),
            (3, tr("Rotina", "Routine"), "settings-routine", "clock"),
            (1, tr("IA", "AI"), "settings-ai", "sparkle"),
            (4, tr("Aparência", "Appearance"), "settings-appearance", "half-circle"),
        ];

        let nav = div()
            .flex()
            .flex_none()
            .gap(px(6.))
            .when(wide, |v| v.flex_col().w(px(200.)).pt(px(32.)))
            .when(!wide, |v| v.w_full().py(px(12.)).border_b_1().border_color(p.line))
            .children(sections.into_iter().map(|(index, name, id, glyph)| {
                crate::widgets::button(id, name, if step == index { Kind::Selected } else { Kind::Ghost }, cx)
                    .h(px(40.))
                    .px(px(if wide { 12. } else { 4. }))
                    .when(!wide, |v| v.flex_1())
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .when(wide, |v| v.w_full().child(crate::widgets::icon(glyph, 16.)))
                            .child(name),
                    )
                    .disabled(self.busy.is_some())
                    .on_click(cx.listener(move |this, _, window, cx| this.go(index, window, cx)))
            }));
        let (heading, body) = match step {
            0 => (tr("Perfil", "Profile"), self.profile(cx)),
            1 => (
                tr("Assistente de IA", "AI assistant"),
                self.assistant(cx)
                    .when(self.provider != Provider::None, |view| view.child(self.connection_test(cx))),
            ),
            3 => (
                tr("Rotina", "Routine"),
                div()
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .child(div().text_size(px(13.)).text_color(p.muted).child(tr(
                        "Escolha as tarefas e reuniões que entram nos novos planos. Abra e salve cada rotina separadamente.",
                        "Choose the tasks and meetings to include in new plans. Open and save each routine separately.",
                    )))
                    .child(self.task_schedule.clone())
                    .child(div().border_t_1().border_color(p.line))
                    .child(self.schedule.clone()),
            ),
            _ => (tr("Aparência", "Appearance"), self.appearance(window, cx)),
        };

        let dirty = self.form(cx) != self.initial;
        let mut section = div().flex_1().min_w_0().min_h_0().flex().flex_col().child(
            div().id(("settings-body", step)).flex_1().min_h_0().overflow_y_scroll().child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(20.))
                    .py(px(if wide { 32. } else { 20. }))
                    .px(px(4.))
                    .child(
                        div()
                            .text_size(px(26.))
                            .line_height(px(36.))
                            .font_weight(FontWeight::BOLD)
                            .child(heading),
                    )
                    .child(body),
            ),
        );
        if let Some(error) = self.error.clone() {
            section = section.child(notice("setup-error", p.danger, error));
        }
        if step < 2 || dirty {
            section = section.child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_end()
                    .gap(px(12.))
                    .py(px(16.))
                    .border_t_1()
                    .border_color(p.line)
                    .child(
                        text_button("setup-back", None, tr("Cancelar", "Cancel"), Kind::Ghost, cx)
                            .disabled(self.busy.is_some())
                            .on_click(cx.listener(|this, _, _, cx| this.close(cx))),
                    )
                    .child(
                        text_button(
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
                        .disabled(!self.can_advance(cx))
                        .on_click(cx.listener(|this, _, window, cx| this.next(window, cx))),
                    ),
            );
        }
        div()
            .id("settings-page")
            .test_support()
            .role(Role::Group)
            .aria_label(tr("Configurações", "Settings"))
            .key_context("Setup")
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &Dismiss, _, cx| this.close(cx)))
            .size_full()
            .bg(p.ground)
            .flex()
            .justify_center()
            .child(
                div()
                    .size_full()
                    .max_w(px(1040.))
                    .px(px(if wide { 32. } else { 16. }))
                    .flex()
                    .when(wide, |v| v.gap(px(44.)))
                    .when(!wide, |v| v.flex_col())
                    .child(nav)
                    .child(section),
            )
            .into_any_element()
    }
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
            0 => self.profile(cx),
            1 => self.assistant(cx),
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
