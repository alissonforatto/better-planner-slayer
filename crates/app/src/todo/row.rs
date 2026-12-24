use super::*;
use planner_core::i18n::tr;

impl TodoView {
    pub(super) fn render_item(&self, index: usize, entry: &Entry, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let p = Palette::of(cx);
        let row = self.rows.get(&entry.id)?;
        let (id, key) = (entry.id, entry.id.as_u64());
        let done = entry.review.status == Status::Done;
        let title: SharedString = entry.item.title.trim().to_string().into();
        let url = entry.item.url.trim().to_string();
        let end_state = entry.item.end_state.trim().to_string();
        let status = match entry.review.status {
            Status::Partial => Some(badge(p.warn, Some("half-circle"), tr("parcial", "partial"))),
            Status::NotDone => Some(badge(p.danger, Some("x-circle"), tr("não feito", "not done"))),
            Status::Done | Status::Unset => None,
        };
        let title_view = if url.is_empty() {
            // As tall as a linked title, whose focus ring takes 2 px on each side.
            div().min_w_0().py(px(2.)).child(title.clone()).into_any_element()
        } else {
            let open = url.clone();
            pressable(
                ("todo-link", key),
                planner_core::trf!("Abrir o link: {title}", "Open link: {title}"),
                cx,
            )
            .role(Role::Link)
            .ml(px(-2.))
            .min_w_0()
            .text_color(if done { p.subtle } else { p.accented.fg })
            .on_click(move |_, _, cx| cx.open_url(&open))
            .child(title.clone())
            .into_any_element()
        };
        let head = div()
            .w_full()
            .flex()
            .items_start()
            .gap(px(12.))
            .py(px(12.))
            .child(
                div().pt(px(4.)).child(
                    Checkbox::new(("todo-done", key))
                        .checked(done)
                        .accessibility_label(planner_core::trf!(
                            "Concluir o item {}: {title}",
                            "Complete item {}: {title}",
                            index + 1
                        ))
                        .on_click(cx.listener(move |this, on: &bool, _, cx| {
                            let on = *on;
                            this.edit_entry(id, cx, |entry| entry.set_done(on));
                        })),
                ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                div()
                                    .min_w_0()
                                    .text_size(px(15.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .when(done, |this| this.line_through().text_color(p.subtle))
                                    .child(title_view),
                            )
                            .children(status)
                            .child(div().flex_1())
                            .when(entry.item.timebox_min > 0, |this| {
                                this.child(
                                    div()
                                        .text_size(px(13.))
                                        .text_color(p.muted)
                                        .child(fmt_minutes(entry.item.timebox_min)),
                                )
                            }),
                    )
                    .when(!end_state.is_empty(), |this| {
                        this.child(
                            div()
                                .mt(px(2.))
                                .text_size(px(12.))
                                .line_height(px(17.))
                                .text_color(if done { p.subtle } else { p.muted })
                                .child(end_state.clone()),
                        )
                    }),
            );

        let subtasks = &entry.review.subtasks;
        let done_tasks = subtasks.iter().filter(|task| task.done).count();
        let tasks = row.subtasks.iter().enumerate().filter_map(|(n, field)| {
            let task = subtasks.iter().find(|task| task.id == field.id)?;
            let (checked, name) = (task.done, task.title.clone());
            let (check_id, remove_id) = (field.id.clone(), field.id.clone());
            let element_key = SharedString::from(format!("{key}-{}", field.id));
            Some(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        Checkbox::new(gpui_kit::ElementId::Name(format!("sub-{element_key}").into()))
                            .checked(checked)
                            .accessibility_label(planner_core::trf!("Concluir {name}", "Complete {name}"))
                            .on_click(cx.listener(move |this, on: &bool, _, cx| {
                                let (on, task_id) = (*on, check_id.clone());
                                this.doc.update(cx, |doc, cx| {
                                    doc.edit(cx, |plan| {
                                        if let Some(task) = subtask(plan, id, &task_id) {
                                            task.done = on;
                                        }
                                    })
                                });
                            })),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            // Reads as a checklist line; the frame appears on hover and while typing.
                            .child(
                                quiet(field.title.is_focused(window, cx), cx).ml(px(-6.)).child(
                                    Input::new(&field.title.state)
                                        .appearance(false)
                                        .h(px(28.))
                                        .aria_label(planner_core::trf!("Subtarefa {}", "Subtask {}", n + 1))
                                        .text_size(px(13.))
                                        .when(checked, |this| this.text_color(p.subtle)),
                                ),
                            ),
                    )
                    .child(
                        icon_button(
                            gpui_kit::ElementId::Name(format!("sub-remove-{element_key}").into()),
                            "x",
                            planner_core::trf!("Remover {name}", "Remove {name}"),
                            Kind::Ghost,
                            cx,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.edit_entry(id, cx, |entry| entry.review.subtasks.retain(|task| task.id != remove_id));
                        })),
                    ),
            )
        });
        let tasks: Vec<_> = tasks.collect();

        let add = div()
            .w_full()
            .mt(px(4.))
            .flex()
            .items_center()
            .gap(px(8.))
            .child(
                div().id(("new-subtask", key)).test_support().flex_1().min_w_0().child(
                    Input::new(&row.new.state)
                        .bg(p.field)
                        .aria_label(planner_core::trf!("Nova subtarefa de {title}", "New subtask for {title}"))
                        .text_size(px(13.)),
                ),
            )
            .child(
                button(
                    ("add-subtask", key),
                    planner_core::trf!("Adicionar subtarefa de {title}", "Add subtask for {title}"),
                    Kind::Secondary,
                    cx,
                )
                .h(px(28.))
                .px(px(8.))
                .child(label(Some("plus"), tr("Adicionar", "Add")))
                .on_click(cx.listener(move |this, _, window, cx| this.add_subtask(id, window, cx))),
            );

        Some(
            card(cx)
                .pb(px(16.))
                .mb(card_gap(cx))
                .child(head)
                .child(
                    div()
                        .w_full()
                        .pl(px(28.))
                        .flex()
                        .flex_col()
                        .gap(px(12.))
                        .child(
                            div()
                                .w_full()
                                .flex()
                                .flex_col()
                                .gap(px(2.))
                                .when(!subtasks.is_empty(), |this| {
                                    this.child(div().text_size(px(12.)).font_weight(FontWeight::MEDIUM).text_color(p.muted).child(
                                        planner_core::trf!(
                                            "Subtarefas · {done_tasks} de {}",
                                            "Subtasks · {done_tasks} of {}",
                                            subtasks.len()
                                        ),
                                    ))
                                })
                                .children(tasks)
                                .child(add),
                        )
                        .child(
                            div()
                                .w_full()
                                .flex()
                                .flex_col()
                                .gap(px(4.))
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(p.muted)
                                        .child(tr("Atualização para o Slack", "Slack update")),
                                )
                                .child(
                                    div().id(("progress-note", key)).test_support().w_full().child(
                                        Textarea::new(&row.note.state)
                                            .bg(p.field)
                                            .aria_label(planner_core::trf!(
                                                "Atualização para o Slack do item {}",
                                                "Slack update for item {}",
                                                index + 1
                                            ))
                                            .text_size(px(13.))
                                            .line_height(px(20.)),
                                    ),
                                ),
                        ),
                )
                .into_any_element(),
        )
    }
}
