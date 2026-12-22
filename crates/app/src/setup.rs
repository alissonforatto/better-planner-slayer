//! The three-step dialog for the first run and for settings.

use gpui_kit::component::Disableable as _;
use gpui_kit::component::FocusTrapElement as _;
use gpui_kit::component::input::{Input, InputEvent, InputMode};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Div, EventEmitter, FocusHandle, FontWeight, Role, SharedString, Subscription, TestSupportExt as _, Window, div,
    hsla, img, px,
};
use planner_core::ai::{self, Detected};
use planner_core::settings::{Provider, Settings};
use planner_core::store::Store;

use crate::fields::{Field, line};
use crate::keys::Dismiss;
use crate::theme::{MONO, Palette};
use crate::widgets::{Kind, icon_button, notice, pressable, text_button};

const STEPS: [&str; 3] = ["Seu perfil", "Assistente de IA", "Confirmar configuração"];

pub enum SetupEvent {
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
    store: Store,
    configured: bool,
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
    pub fn new(store: Store, settings: Settings, configured: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let user = Field::watch(
            line(&settings.user, "Seu nome", window, cx),
            window,
            cx,
            |_: &mut Self, _, _, cx| cx.notify(),
        );
        let repo = Field::watch(
            line(&settings.repo, "Caminho da pasta de avaliações", window, cx),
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
            store,
            configured,
            provider: settings.provider,
            user,
            repo,
            step: 0,
            detection: None,
            busy: None,
            error: None,
            verified: false,
            help_open: settings.provider == Provider::Anthropic,
            focus: cx.focus_handle(),
            _enter: enter,
        }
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
        self.busy.is_none() && !self.form(cx).user.is_empty() && !(self.step == 1 && self.unavailable())
    }

    fn go(&mut self, step: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.step = step;
        self.error = None;
        if step == 0 {
            self.user.focus(window, cx);
        } else {
            // The control that had focus is gone; keep the keyboard inside the dialog.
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
        if self.step < 2 {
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

    fn close(&mut self, cx: &mut Context<Self>) {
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
                if !this.configured && first && this.provider == Provider::None && candidates.len() == 1 {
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

    fn option(&self, provider: Provider, id: &'static str, status: &'static str, disabled: bool, cx: &mut Context<Self>) -> AnyElement {
        let p = Palette::of(cx);
        let on = self.provider == provider;
        let dot = div()
            .flex_none()
            .size(px(16.))
            .rounded_full()
            .border_1()
            .border_color(if on { p.accent } else { p.line_strong })
            .flex()
            .items_center()
            .justify_center()
            .when(on, |this| this.child(div().size(px(8.)).rounded_full().bg(p.accent)));
        pressable(id, format!("{}: {status}", provider.label()), cx)
            .role(Role::RadioButton)
            .aria_selected(on)
            .w_full()
            .flex()
            .items_center()
            .gap(px(12.))
            .px(px(12.))
            .py(px(8.))
            .rounded(px(12.))
            .border_color(if on { p.accent } else { p.line })
            .border_1()
            .when(on, |this| this.bg(p.accented.soft))
            .when(disabled, |this| this.opacity(0.55).cursor_default().tab_stop(false))
            .when(!disabled, |this| {
                this.hover(|style| style.border_color(p.accent))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.provider = provider;
                        this.verified = false;
                        this.error = None;
                        cx.notify();
                    }))
            })
            .child(dot)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_wrap()
                    .justify_between()
                    .items_baseline()
                    .gap_x(px(8.))
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(provider.label()))
                    .child(div().text_size(px(13.)).text_color(p.muted).child(status)),
            )
            .into_any_element()
    }

    fn profile(&self, cx: &mut Context<Self>) -> Div {
        let p = Palette::of(cx);
        let field = |name: &'static str, hint: Option<&'static str>, id: &'static str, field: &Field<InputMode>| {
            div()
                .w_full()
                .child(
                    div()
                        .mb(px(4.))
                        .flex()
                        .gap(px(6.))
                        .text_size(px(12.))
                        .child(div().font_weight(FontWeight::MEDIUM).text_color(p.muted).child(name))
                        .children(hint.map(|hint| div().text_color(p.subtle).child(hint))),
                )
                .child(
                    div()
                        .id(id)
                        .test_support()
                        .w_full()
                        .child(Input::new(&field.state).aria_label(name).text_size(px(13.))),
                )
        };
        let note = |text: &'static str| {
            div()
                .w_full()
                .text_size(px(13.))
                .line_height(px(20.))
                .text_color(p.muted)
                .child(text)
        };
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(field("Nome ou ID do Slack", None, "setup-user", &self.user))
            .child(field("Pasta local do repositório de avaliações", Some("Opcional"), "setup-repo", &self.repo))
            .child(note("Para ver seu histórico e coaching, indique a pasta que contém portfolio.json. Sem ela, você ainda pode planejar e usar IA com critérios gerais."))
            .child(note("Seus planos ficam neste computador. Alterar o nome não separa os arquivos por pessoa."))
    }

    fn assistant(&self, cx: &mut Context<Self>) -> Div {
        let p = Palette::of(cx);
        let ids = ["provider-codex", "provider-claude", "provider-copilot"];
        let install: [(&str, &str); 3] = [
            ("npm install -g @openai/codex", "codex login"),
            ("npm install -g @anthropic-ai/claude-code", "claude auth login"),
            ("npm install -g @github/copilot", "copilot login"),
        ];
        let detecting = self.busy == Some(Busy::Detect);
        let mut options = div()
            .id("providers")
            .role(Role::RadioGroup)
            .aria_label("Assistente de IA")
            .w_full()
            .flex()
            .flex_col()
            .gap(px(8.));
        for (at, cli) in Provider::CLIS.into_iter().enumerate() {
            let found = self.detection.map(|found| found[at]);
            let status = match found {
                None => "Aguardando",
                Some(Detected::Missing) => "Não detectado",
                Some(Detected::Installed) => "Instalado · testar login",
                Some(Detected::SignedIn) => "Login detectado",
                Some(Detected::NeedsLogin) => "Verifique o login",
            };
            let disabled = matches!(found, None | Some(Detected::Missing));
            options = options.child(self.option(cli, ids[at], status, disabled, cx));
        }
        options = options.child(self.option(Provider::None, "provider-none", "Somente planejamento", false, cx));
        let help_open = self.help_open || self.provider == Provider::Anthropic;

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.))
                    .child(div().text_size(px(13.)).text_color(p.muted).child(if detecting { "Detectando ferramentas…" } else { "Ferramentas locais" }))
                    .child(
                        text_button("detect", None, "Verificar novamente", Kind::Secondary, cx)
                            .h(px(28.))
                            .px(px(8.))
                            .disabled(self.busy.is_some())
                            .on_click(cx.listener(|this, _, _, cx| this.detect(cx))),
                    ),
            )
            .child(options)
            .child(crate::panels::disclosure(
                "install-help",
                "Instalação, login e API da Anthropic",
                None,
                help_open,
                cx.listener(move |this, _, _, cx| {
                    this.help_open = !help_open;
                    cx.notify();
                }),
                cx,
            ))
            .when(help_open, |this| {
                this.children(Provider::CLIS.into_iter().zip(install).map(|(cli, (add, login))| {
                    div()
                        .w_full()
                        .child(div().text_size(px(13.)).font_weight(FontWeight::BOLD).child(cli.label()))
                        .child(
                            div()
                                .mt(px(4.))
                                .p(px(8.))
                                .rounded(px(8.))
                                .bg(p.hover)
                                .font_family(MONO)
                                .text_size(px(12.))
                                .line_height(px(17.))
                                .child(add)
                                .child(login),
                        )
                }))
                .child(self.option(Provider::Anthropic, "provider-anthropic", "ANTHROPIC_API_KEY ou ant auth login", false, cx))
            })
            .child(div().w_full().text_size(px(13.)).line_height(px(20.)).text_color(p.muted).child(
                "Rascunhos e avaliações enviam seu plano, notas e contexto disponível ao serviço escolhido. O uso pode consumir sua cota. Não há troca automática de serviço.",
            ))
    }

    fn confirm(&self, cx: &mut Context<Self>) -> Div {
        let p = Palette::of(cx);
        let form = self.form(cx);
        let repo = if form.repo.is_empty() {
            "Sem repositório de avaliações".to_string()
        } else {
            form.repo.clone()
        };
        let summary = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(format!("{} · {}", form.user, self.provider.label())),
            )
            .child(div().text_size(px(13.)).text_color(p.muted).child(repo));
        if self.provider == Provider::None {
            return summary.child(
                div()
                    .text_size(px(13.))
                    .text_color(p.muted)
                    .child("Você pode ativar a IA nas configurações a qualquer momento."),
            );
        }
        let testing = self.busy == Some(Busy::Test);
        let confirmed = SharedString::from(format!("Conexão confirmada com {}.", self.provider.label()));
        summary
            .child(
                div()
                    .text_size(px(13.))
                    .line_height(px(20.))
                    .text_color(p.muted)
                    .child("O teste envia uma solicitação curta sem dados do seu plano. Você também pode salvar sem testar."),
            )
            .child(
                div().flex().child(
                    text_button(
                        "test-connection",
                        None,
                        if testing { "Testando…" } else { "Testar conexão" },
                        Kind::Secondary,
                        cx,
                    )
                    .disabled(self.busy.is_some())
                    .on_click(cx.listener(|this, _, _, cx| this.test(cx))),
                ),
            )
            .when(self.verified, |this| {
                this.child(
                    div()
                        .id("verified")
                        .test_support()
                        .role(Role::Status)
                        .aria_label(confirmed.clone())
                        .text_size(px(13.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.ok.fg)
                        .child(confirmed),
                )
            })
    }
}

impl Render for SetupView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::of(cx);
        let step = self.step;
        let kicker = format!(
            "{} · {}/3",
            if self.configured {
                "Configurações"
            } else {
                "Boas-vindas ao PLANNERSLAYER"
            },
            step + 1
        );
        let body = match step {
            0 => self.profile(cx),
            1 => self.assistant(cx),
            _ => self.confirm(cx),
        };
        let height = f32::from(window.viewport_size().height);
        let back = if step > 0 {
            "Voltar"
        } else if self.configured {
            "Cancelar"
        } else {
            "Mais tarde"
        };
        let advance = match (step, self.busy) {
            (2, Some(Busy::Save)) => "Salvando…",
            (2, _) => "Salvar configurações",
            _ => "Continuar",
        };
        let can_advance = self.can_advance(cx);

        let card = div()
            .id("setup")
            .test_support()
            .role(Role::Dialog)
            .aria_label(SharedString::from(format!("{kicker}: {}", STEPS[step])))
            .key_context("Setup")
            .track_focus(&self.focus)
            .occlude()
            .flex()
            .flex_col()
            .w_full()
            .max_w(px(544.))
            .max_h(px((height - 110.).max(320.)))
            .rounded(px(16.))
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
                                    .child(STEPS[step]),
                            ),
                    )
                    .child(
                        icon_button("close-setup", "x", "Fechar configurações", Kind::Ghost, cx)
                            .disabled(self.busy.is_some())
                            .on_click(cx.listener(|this, _, _, cx| this.close(cx))),
                    ),
            )
            .child(
                div()
                    .id("setup-body")
                    .min_h_0()
                    .overflow_y_scroll()
                    .px(px(24.))
                    .py(px(20.))
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .child(body)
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
    }
}
