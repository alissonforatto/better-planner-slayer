use super::*;
use planner_core::i18n::tr;

impl ItemEditor {
    pub(super) fn render_fields(
        &self,
        entry: &Entry,
        index: usize,
        count: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = Palette::of(cx);
        let at = columns(window);
        let roomy = at.main >= ROOMY_ROW + CARD_INSET;
        let indented = crate::widgets::content_width(window) >= crate::widgets::breakpoint::SM;
        let indent = px(if indented { 32. } else { 0. });
        let n = index + 1;
        let key = self.id.as_u64();
        let inputs = self.inputs(entry, window, cx);
        let item = &entry.item;
        let checks = self.doc.read(cx).checks();
        let pending = checks.of(self.id);
        use checks::Field as F;
        let [title_issues, url_issues, timebox_issues, end_issues, validation_issues, risk_issues] =
            [F::Title, F::Url, F::Timebox, F::EndState, F::Validation, F::Risk].map(|field| issue_list(pending, field, cx));
        let custom_value = item.timebox_min > 0 && !TIMEBOXES.contains(&item.timebox_min);
        let show_custom = self.custom_open || custom_value;
        let show_risk = self.risk_open || !item.risk.is_empty() || pending.iter().any(|c| c.field == Some(checks::Field::Risk));

        let verdict = if pending.is_empty() {
            (!item.is_blank()).then(|| badge(p.ok, Some("check-circle"), "ok"))
        } else {
            let worst = pending.iter().map(|c| c.severity).max().unwrap_or(Severity::Warn);
            let text = format!(
                "{} {}",
                pending.len(),
                if pending.len() == 1 {
                    tr("pendência", "issue")
                } else {
                    tr("pendências", "issues")
                }
            );
            Some(badge(status_tone(worst, cx), Some("alert"), text))
        };
        let title = div()
            .id(("item-title", key))
            .test_support()
            .flex_1()
            .min_w_0()
            .text_size(px(15.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(
                // Pulls the field's inset back so an open title lines up with a collapsed one.
                quiet(inputs.title.is_focused(window, cx), cx).ml(px(-5.)).child(
                    Textarea::new(&inputs.title.state)
                        .appearance(false)
                        .xsmall()
                        .py(px(6.))
                        .aria_label(planner_core::trf!("Título do item {n}", "Title of item {n}"))
                        .text_size(px(15.))
                        .line_height(px(20.)),
                ),
            );
        let head = div()
            .w_full()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.))
            .child(number_chip(n, cx))
            .child(title)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .when(!roomy, |this| this.w_full().pl(indent).justify_between())
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .when(item.timebox_min > 0, |this| {
                                this.child(
                                    div()
                                        .text_size(px(13.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .child(fmt_minutes(item.timebox_min)),
                                )
                            })
                            .children(verdict),
                    )
                    // The controls are drawn last, over this gap, so Tab goes from the title to the fields.
                    .child(div().flex_none().w(px(CONTROLS)).h(px(28.))),
            );
        // Shares the head's grid cell, so the buttons follow the head however far the title wraps.
        let controls = div()
            .row_start(1)
            .col_start(1)
            .flex()
            .justify_end()
            .when(roomy, |this| this.items_center())
            .when(!roomy, |this| this.items_end())
            .child(self.controls(index, count, cx));

        let link = div()
            .mt(px(4.))
            .pl(indent)
            .flex()
            .items_center()
            .gap(px(8.))
            .child(icon("link", 16.).text_color(p.subtle))
            .child(
                // Pulled toward the icon by the field's own inner padding.
                quiet(inputs.url.is_focused(window, cx), cx)
                    .ml(px(-6.))
                    .id(("item-url", key))
                    .test_support()
                    .flex_1()
                    .min_w_0()
                    .child(
                        Input::new(&inputs.url.state)
                            .appearance(false)
                            .id(("url-input", key))
                            .aria_label(planner_core::trf!(
                                "Link do item {n} (ticket ou PR)",
                                "Link for item {n} (ticket or PR)"
                            ))
                            .text_size(px(13.))
                            .text_color(p.muted),
                    ),
            )
            .child(
                Checkbox::new(("carry-over", key))
                    .checked(item.carry_over)
                    .accessibility_label(planner_core::trf!("Item {n} é carry-over", "Item {n} is a carry-over"))
                    .on_click(cx.listener(|this, checked: &bool, _, cx| {
                        let (id, checked) = (this.id, *checked);
                        this.doc
                            .update(cx, |doc, cx| set_item(doc, cx, id, |item| item.carry_over = checked));
                    }))
                    .child(
                        div()
                            .text_size(px(12.))
                            .line_height(px(18.))
                            .text_color(p.muted)
                            .child("carry-over"),
                    ),
            );

        let mut chips = div()
            .id(("timebox", key))
            .role(Role::Group)
            .aria_label(planner_core::trf!("Timebox do item {n}", "Timebox for item {n}"))
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(6.));
        for (i, minutes) in TIMEBOXES.into_iter().enumerate() {
            let on = item.timebox_min == minutes;
            let text = fmt_minutes(minutes);
            chips = chips.child(
                button(
                    ("chip", key * 1000 + u64::from(minutes)),
                    text.clone(),
                    if on { Kind::Selected } else { Kind::Secondary },
                    cx,
                )
                .h(px(28.))
                .px(px(8.))
                .toggled(on)
                .when(i == 0, |this| this.track_focus(&self.timebox_focus))
                .child(label(None, text))
                .on_click(cx.listener(move |this, _, window, cx| this.set_timebox(minutes, window, cx))),
            );
        }
        chips = chips.child(
            button(
                ("chip-other", key),
                tr("Outro", "Other"),
                if show_custom { Kind::Selected } else { Kind::Secondary },
                cx,
            )
            .h(px(28.))
            .px(px(8.))
            .toggled(show_custom)
            .child(label(None, tr("Outro", "Other")))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.custom_open = custom_value || !this.custom_open;
                if this.custom_open
                    && let Some(inputs) = this.inputs.get()
                {
                    inputs.minutes.focus(window, cx);
                }
                cx.notify();
            })),
        );
        if show_custom {
            chips = chips.child(
                div().id(("item-minutes", key)).test_support().w(px(80.)).child(
                    Input::new(&inputs.minutes.state)
                        .bg(p.field)
                        .id(("minutes-input", key))
                        .aria_label(planner_core::trf!(
                            "Timebox do item {n} em minutos",
                            "Timebox for item {n} in minutes"
                        ))
                        .h(px(28.))
                        .text_size(px(13.)),
                ),
            );
        }

        let stacked = !indented
            || matches!(
                p.style,
                planner_core::settings::ThemeChoice::Solarized | planner_core::settings::ThemeChoice::Dracula
            );
        let row = |name: &'static str, hint: Option<&'static str>, control: AnyElement, issues: Option<Div>| {
            div()
                .flex()
                .when(stacked, |this| this.flex_col().gap(px(4.)))
                .when(!stacked, |this| this.gap(px(12.)))
                .child(
                    div()
                        .flex_none()
                        .when(!stacked, |this| this.w(px(if at.main >= 560. { 192. } else { 130. })).pt(px(6.)))
                        .text_size(px(12.))
                        .line_height(px(16.))
                        .text_color(p.muted)
                        .child(div().font_weight(FontWeight::MEDIUM).child(name))
                        .children(hint.map(|hint| div().text_color(p.subtle).child(hint))),
                )
                .child(div().flex_1().min_w_0().child(control).children(issues))
        };
        let text = |id: &'static str, field: &Field<TextareaMode>, name: String| {
            div()
                .id((id, key))
                .test_support()
                .w_full()
                .child(
                    Textarea::new(&field.state)
                        .bg(p.field)
                        .aria_label(name)
                        .text_size(px(13.))
                        .line_height(px(20.)),
                )
                .into_any_element()
        };

        let mut grid = div()
            .mt(px(12.))
            .pl(indent)
            .flex()
            .flex_col()
            .gap(px(if p.compact() { 6. } else { 12. }))
            .child(row("Timebox", None, chips.into_any_element(), timebox_issues));
        if item.carry_over {
            grid = grid.child(row(
                tr("Já feito", "Already done"),
                None,
                text(
                    "item-done",
                    &inputs.already_done,
                    planner_core::trf!("Já feito do item {n}", "Already done for item {n}"),
                ),
                None,
            ));
        }
        grid = grid
            .child(row(
                tr("Fim do dia", "End-of-day outcome"),
                Some(tr("o resultado, não a atividade", "the expected outcome")),
                text(
                    "item-end",
                    &inputs.end_state,
                    planner_core::trf!("Fim do dia do item {n}", "End-of-day outcome for item {n}"),
                ),
                end_issues,
            ))
            .child(row(
                tr("Validação", "Validation"),
                Some(tr("como alguém confere amanhã", "how someone can verify it tomorrow")),
                text(
                    "item-validation",
                    &inputs.validation,
                    planner_core::trf!("Validação do item {n}", "Validation for item {n}"),
                ),
                validation_issues,
            ));
        grid = if show_risk {
            grid.child(row(
                tr("Dependência/risco", "Dependency or risk"),
                Some(tr("opcional", "optional")),
                text(
                    "item-risk",
                    &inputs.risk,
                    planner_core::trf!("Dependência/risco do item {n}", "Dependency or risk for item {n}"),
                ),
                risk_issues,
            ))
        } else {
            let add = button(("add-risk", key), tr("Dependência/risco", "Dependency or risk"), Kind::Ghost, cx)
                .h(px(28.))
                .px(px(8.))
                .child(label(Some("plus"), tr("Dependência/risco", "Dependency or risk")))
                .on_click(cx.listener(|this, _, window, cx| this.focus_field(checks::Field::Risk, window, cx)));
            grid.child(
                div()
                    .flex()
                    .when(!stacked, |this| this.pl(px(if at.main >= 560. { 196. } else { 134. })))
                    .child(add),
            )
        };

        let note = self.ai_note(cx).map(|(note, stale)| {
            let heading = if stale {
                tr("IA (desatualizada):", "AI (outdated):")
            } else {
                tr("IA:", "AI:")
            };
            let spoken = format!("{heading} {} {}", note.issues.join(" "), note.suggestion);
            div()
                .id(("ai-note", key))
                .test_support()
                .role(Role::Note)
                .aria_label(SharedString::from(spoken))
                .mt(px(12.))
                .ml(indent)
                .p(px(8.))
                .flex()
                .items_start()
                .gap(px(8.))
                .rounded(px(6.))
                .border_1()
                .border_color(p.accented.line)
                .bg(p.accented.soft)
                .text_color(p.accented.fg)
                .text_size(px(12.))
                .line_height(px(17.))
                .child(icon("sparkle", 14.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().font_weight(FontWeight::BOLD).child(heading))
                        .child(note.issues.join(" "))
                        .when(!note.suggestion.is_empty(), |this| {
                            this.child(div().mt(px(4.)).italic().child(planner_core::trf!(
                                "Sugestão: {}",
                                "Suggestion: {}",
                                note.suggestion
                            )))
                        }),
                )
        });

        div()
            .w_full()
            .py(px(16.))
            .grid()
            .grid_cols(1)
            .child(head.row_start(1).col_start(1))
            .children(title_issues.map(|list| list.pl(indent)))
            .child(link)
            .children(url_issues.map(|list| list.pl(px(if indented { 60. } else { 28. }))))
            .child(grid)
            .children(note)
            .child(controls)
            .into_any_element()
    }
}

/// What is wrong with one field, listed right under it.
fn issue_list(pending: &[Check], field: checks::Field, cx: &gpui_kit::App) -> Option<Div> {
    let found: Vec<&Check> = pending.iter().filter(|c| c.field == Some(field)).collect();
    if found.is_empty() {
        return None;
    }
    Some(
        div()
            .mt(px(4.))
            .flex()
            .flex_col()
            .gap(px(2.))
            .children(found.into_iter().map(|check| {
                div()
                    .flex()
                    .items_start()
                    .gap(px(6.))
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .text_color(status_tone(check.severity, cx).fg)
                    .child(check_icon(check.severity, 14., cx))
                    .child(div().flex_1().min_w_0().child(check.text.clone()))
            })),
    )
}
