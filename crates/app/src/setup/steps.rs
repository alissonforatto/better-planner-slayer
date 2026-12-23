use super::*;
use planner_core::i18n::tr;
use planner_core::trf;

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
            .rounded(px(p.panel_radius()))
            .border_color(if on { p.accent } else { p.line })
            .border_1()
            .bg(if on { p.accented.soft } else { p.surface })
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

    /// The wizard stacks these; the settings page passes `rows`.
    pub(super) fn profile(&self, rows: Option<Rows>, cx: &mut Context<Self>) -> Div {
        let p = Palette::of(cx);
        let title = |name: &'static str, hint: Option<&'static str>| {
            div()
                .flex()
                .gap(px(6.))
                .text_size(px(13.))
                .child(div().font_weight(FontWeight::SEMIBOLD).child(name))
                .children(hint.map(|hint| div().text_color(p.subtle).child(hint)))
        };
        let input = |name: &'static str, id: &'static str, field: &Field<InputMode>| {
            div()
                .id(id)
                .test_support()
                .w_full()
                .child(Input::new(&field.state).bg(p.field).aria_label(name).text_size(px(13.)))
        };
        let note = |text: &'static str| {
            div()
                .w_full()
                .mt(px(6.))
                .text_size(px(12.))
                .line_height(px(18.))
                .text_color(p.muted)
                .child(text)
        };
        let languages = div()
            .id("languages")
            .role(Role::RadioGroup)
            .aria_label(tr("Idioma", "Language"))
            .flex()
            .items_center()
            .flex_wrap()
            .gap(px(8.))
            .when(rows.is_none(), |view| view.child(title(tr("Idioma", "Language"), None)))
            .when(rows.is_some_and(|rows| rows.control.is_some()), |view| view.justify_end())
            .children(
                [
                    ("language-pt", "Português (Brasil)", Language::Pt),
                    ("language-en", "English", Language::En),
                ]
                .into_iter()
                .map(|(id, name, selected)| {
                    let active = selected == language();
                    text_button(
                        id,
                        active.then_some("check"),
                        name,
                        if active { Kind::Selected } else { Kind::Secondary },
                        cx,
                    )
                    .role(Role::RadioButton)
                    .aria_selected(active)
                    .on_click(cx.listener(move |this, _, window, cx| this.change_language(selected, window, cx)))
                }),
            );
        let name_label = tr("Nome ou ID do Slack", "Name or Slack ID");
        let name_note = tr(
            "Seus planos ficam neste computador. Alterar o nome não separa os arquivos por pessoa.",
            "Your plans stay on this computer. Changing the name does not create separate files for each person.",
        );
        let repo_label = tr("Pasta local do repositório de avaliações", "Local review repository folder");
        let repo_note = tr(
            "Para ver seu histórico e coaching, indique a pasta que contém portfolio.json. Sem ela, você ainda pode planejar e usar IA com critérios gerais.",
            "To see your history and coaching, select the folder containing portfolio.json. Without it, you can still plan and use AI with general criteria.",
        );
        let name_input = input(name_label, "setup-user", &self.user);
        let repo_input = input(repo_label, "setup-repo", &self.repo);
        let repo_title = title(repo_label, Some(tr("Opcional", "Optional")));

        let Some(rows) = rows else {
            let name = div()
                .w_full()
                .child(title(name_label, None).mb(px(4.)))
                .child(name_input)
                .child(note(name_note));
            let repo = div().w_full().child(repo_title.mb(px(4.))).child(repo_input).child(note(repo_note));
            return div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(16.))
                .child(languages)
                .child(name)
                .child(repo)
                .child(self.task_schedule.clone())
                .child(self.schedule.clone());
        };
        let line = || div().w_full().border_t_1().border_color(p.line);
        card(cx)
            .flex()
            .flex_col()
            .child(setting(rows, title(tr("Idioma", "Language"), None), languages))
            .child(line())
            .child(setting(
                rows,
                div().child(title(name_label, None)).child(note(name_note)),
                name_input,
            ))
            .child(line())
            .child(setting(rows, div().child(repo_title).child(note(repo_note)), repo_input))
    }

    pub(super) fn assistant(&self, rows: Option<Rows>, cx: &mut Context<Self>) -> Div {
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
            .aria_label(tr("Assistente de IA", "AI assistant"))
            .w_full()
            .flex()
            .flex_col()
            .gap(px(8.));
        for (at, cli) in Provider::CLIS.into_iter().enumerate() {
            let found = self.detection.map(|found| found[at]);
            let status = match found {
                None => tr("Aguardando", "Waiting"),
                Some(Detected::Missing) => tr("Não detectado", "Not detected"),
                Some(Detected::Installed) => tr("Instalado · testar login", "Installed · test login"),
                Some(Detected::SignedIn) => tr("Login detectado", "Signed in"),
                Some(Detected::NeedsLogin) => tr("Verifique o login", "Check your login"),
            };
            let disabled = matches!(found, None | Some(Detected::Missing));
            options = options.child(self.option(cli, ids[at], status, disabled, cx));
        }
        options = options.child(self.option(
            Provider::None,
            "provider-none",
            tr("Somente planejamento", "Planning only"),
            false,
            cx,
        ));
        let help_open = self.help_open || self.provider == Provider::Anthropic;

        let tools = div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child(if detecting {
            tr("Detectando ferramentas…", "Detecting tools…")
        } else {
            tr("Ferramentas locais", "Local tools")
        });
        let again = text_button("detect", None, tr("Verificar novamente", "Check again"), Kind::Secondary, cx)
            .h(px(28.))
            .px(px(8.))
            .disabled(self.busy.is_some())
            .on_click(cx.listener(|this, _, _, cx| this.detect(cx)));
        let privacy = div().w_full().text_size(px(12.)).line_height(px(18.)).text_color(p.muted).child(
            tr("Rascunhos e avaliações enviam seu plano, notas e contexto disponível ao serviço escolhido. O uso pode consumir sua cota. Não há troca automática de serviço.", "Drafts and reviews send your plan, notes, and available context to the selected service. This may use your quota. The app does not switch services automatically."),
        );
        let help = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(crate::panels::disclosure(
                "install-help",
                tr("Instalação, login e API da Anthropic", "Installation, login, and Anthropic API"),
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
                .child(self.option(
                    Provider::Anthropic,
                    "provider-anthropic",
                    tr("Usa a variável ANTHROPIC_API_KEY", "Uses the ANTHROPIC_API_KEY variable"),
                    false,
                    cx,
                ))
            });

        let Some(rows) = rows else {
            return div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(div().flex().items_center().justify_between().gap(px(8.)).child(tools).child(again))
                .child(options)
                .child(help)
                .child(privacy);
        };
        let line = || div().w_full().border_t_1().border_color(p.line);
        card(cx)
            .flex()
            .flex_col()
            .child(setting(
                rows,
                div()
                    .child(tools)
                    .child(privacy.mt(px(6.)))
                    .child(div().flex().mt(px(10.)).child(again)),
                options,
            ))
            .child(line())
            .child(div().w_full().py(px(12.)).child(help))
            .when(self.provider != Provider::None, |view| {
                view.child(line()).child(setting(rows, self.test_note(cx), self.test_button(cx)))
            })
    }

    pub(super) fn confirm(&self, cx: &mut Context<Self>) -> Div {
        let p = Palette::of(cx);
        let form = self.form(cx);
        let repo = if form.repo.is_empty() {
            tr("Sem repositório de avaliações", "No review repository").to_string()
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
            return summary.child(div().text_size(px(13.)).text_color(p.muted).child(tr(
                "Você pode ativar a IA nas configurações a qualquer momento.",
                "You can enable AI in settings at any time.",
            )));
        }
        summary.child(
            div()
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(self.test_note(cx))
                .child(self.test_button(cx)),
        )
    }

    fn test_note(&self, cx: &gpui_kit::App) -> Div {
        div()
            .text_size(px(13.))
            .line_height(px(20.))
            .text_color(Palette::of(cx).muted)
            .child(tr(
                "O teste envia uma solicitação curta sem dados do seu plano. Você também pode salvar sem testar.",
                "The test sends a short request without any plan data. You can also save without testing.",
            ))
    }

    fn test_button(&self, cx: &mut Context<Self>) -> Div {
        let p = Palette::of(cx);
        let testing = self.busy == Some(Busy::Test);
        let confirmed = SharedString::from(trf!(
            "Conexão confirmada com {}.",
            "Connection verified with {}.",
            self.provider.label()
        ));
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div().flex().child(
                    text_button(
                        "test-connection",
                        None,
                        if testing {
                            tr("Testando…", "Testing…")
                        } else {
                            tr("Testar conexão", "Test connection")
                        },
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
