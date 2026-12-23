use super::*;

impl SetupView {
    pub(super) fn option(
        &self,
        provider: Provider,
        id: &'static str,
        status: &'static str,
        disabled: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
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

    pub(super) fn profile(&self, cx: &mut Context<Self>) -> Div {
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
                        .child(Input::new(&field.state).bg(p.field).aria_label(name).text_size(px(13.))),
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
            .when(!self.standard, |view| view.child(self.task_schedule.clone()).child(self.schedule.clone()))
    }

    pub(super) fn assistant(&self, cx: &mut Context<Self>) -> Div {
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
                .child(self.option(Provider::Anthropic, "provider-anthropic", "Usa a variável ANTHROPIC_API_KEY", false, cx))
            })
            .child(div().w_full().text_size(px(13.)).line_height(px(20.)).text_color(p.muted).child(
                "Rascunhos e avaliações enviam seu plano, notas e contexto disponível ao serviço escolhido. O uso pode consumir sua cota. Não há troca automática de serviço.",
            ))
    }

    pub(super) fn confirm(&self, cx: &mut Context<Self>) -> Div {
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
        summary.child(self.connection_test(cx))
    }

    pub(super) fn connection_test(&self, cx: &mut Context<Self>) -> Div {
        let p = Palette::of(cx);
        let testing = self.busy == Some(Busy::Test);
        let confirmed = SharedString::from(format!("Conexão confirmada com {}.", self.provider.label()));
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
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
