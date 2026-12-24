//! Recurring tasks and meetings share a calendar editor. Each date retains its own edits.
use crate::document::Document;
use crate::fields::{Field, digits, line};
use crate::theme::Palette;
use crate::widgets::{Kind, button, card, icon_button, label, text_button};
use gpui_kit::component::input::{Input, InputMode};
use gpui_kit::prelude::*;
use gpui_kit::{App, Context, Entity, FontWeight, Window, div, px};
use planner_core::i18n::{Language, language, tr};
use planner_core::schedule::{Frequency, Routine, Schedule, Template, WORKDAYS};

fn weekday_labels() -> [&'static str; 7] {
    [
        tr("Seg", "Mon"),
        tr("Ter", "Tue"),
        tr("Qua", "Wed"),
        tr("Qui", "Thu"),
        tr("Sex", "Fri"),
        tr("Sáb", "Sat"),
        tr("Dom", "Sun"),
    ]
}

/// When a routine repeats, in a few words.
fn repeats(item: &Template) -> String {
    let days = |separator| {
        let names = weekday_labels().into_iter().zip(item.days).filter(|(_, on)| *on);
        names.map(|(name, _)| name).collect::<Vec<_>>().join(separator)
    };
    let ordinal = match item.frequency {
        Frequency::Weekly if item.days == [true; 7] => return tr("Todos os dias", "Every day").into(),
        Frequency::Weekly if item.days == WORKDAYS => return tr("Seg a Sex", "Mon to Fri").into(),
        Frequency::Weekly => return days(", "),
        Frequency::First => tr("1ª", "1st"),
        Frequency::Second => tr("2ª", "2nd"),
        Frequency::Third => tr("3ª", "3rd"),
        Frequency::Fourth => tr("4ª", "4th"),
        Frequency::Fifth => tr("5ª", "5th"),
        Frequency::Last => tr("Última", "Last"),
    };
    planner_core::trf!("{ordinal} {} do mês", "{ordinal} {} of the month", days(", "))
}

struct Row {
    frequency: Frequency,
    alternate: Option<(Frequency, [bool; 7])>,
    details: Option<[Field<InputMode>; 3]>,
    key: usize,
    name: Field<InputMode>,
    minutes: Field<InputMode>,
    days: [bool; 7],
}

fn name_placeholder(tasks: bool) -> &'static str {
    if tasks {
        tr("Título da tarefa", "Task title")
    } else {
        tr("Nome da reunião", "Meeting name")
    }
}

fn detail_placeholders() -> [&'static str; 3] {
    [
        tr("Fim do dia esperado", "Expected end-of-day outcome"),
        tr("Como validar", "How to validate"),
        tr("Link opcional", "Optional link"),
    ]
}

pub struct Editor {
    language: Language,
    routine: Routine,
    doc: Entity<Document>,
    _document: gpui_kit::Subscription,
    original: Option<Schedule>,
    rows: Vec<Row>,
    next_key: usize,
    error: Option<String>,
    /// The saved routine, read when the settings page shows it. The plan only has a button to open the editor.
    listed: Option<Schedule>,
}

impl Editor {
    pub fn tasks(doc: Entity<Document>, cx: &mut Context<Self>) -> Self {
        Self {
            routine: Routine::Tasks,
            ..Self::new(doc, cx)
        }
    }

    pub fn new(doc: Entity<Document>, cx: &mut Context<Self>) -> Self {
        Self {
            language: language(),
            routine: Routine::Meetings,
            _document: cx.observe(&doc, |_, _, cx| cx.notify()),
            doc,
            original: None,
            rows: vec![],
            next_key: 0,
            error: None,
            listed: None,
        }
    }
    /// Reads the saved routine to list it while the editor is closed.
    pub fn list(&mut self, cx: &mut Context<Self>) {
        match self.doc.read(cx).store().load_routine(self.routine) {
            Ok(schedule) => self.listed = Some(schedule),
            Err(e) => self.error = Some(e.to_string()),
        }
        cx.notify();
    }
    fn add(&mut self, item: &Template, window: &mut Window, cx: &mut Context<Self>) {
        let tasks = self.routine == Routine::Tasks;
        let name = line(&item.name, name_placeholder(tasks), window, cx);
        let details = tasks.then(|| {
            [
                (&item.outcome, detail_placeholders()[0]),
                (&item.validation, detail_placeholders()[1]),
                (&item.url, detail_placeholders()[2]),
            ]
            .map(|(value, hint)| {
                let state = line(value, hint, window, cx);
                Field::watch(state, window, cx, |_: &mut Self, _, _, cx| cx.notify())
            })
        });
        let minutes = line(&item.minutes.to_string(), "min", window, cx);
        minutes.update(cx, |state, cx| state.set_validator(digits, cx));
        self.rows.push(Row {
            details,
            key: self.next_key,
            name: Field::watch(name, window, cx, |_: &mut Self, _, _, cx| cx.notify()),
            minutes: Field::watch(minutes, window, cx, |_: &mut Self, _, _, cx| cx.notify()),
            frequency: item.frequency,
            alternate: None,
            days: item.days,
        });
        self.next_key += 1;
    }
    fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.error = None;
        self.rows.clear();
        match self.doc.read(cx).store().load_routine(self.routine) {
            Ok(schedule) => {
                for item in &schedule.0 {
                    self.add(item, window, cx)
                }
                self.original = Some(schedule);
            }
            Err(e) => self.error = Some(e.to_string()),
        }
        cx.notify();
    }
    fn close(&mut self, cx: &mut Context<Self>) {
        self.original = None;
        self.rows.clear();
        self.error = None;
        if self.listed.is_some() {
            self.list(cx);
        }
        cx.notify();
    }
    fn draft(&self, cx: &App) -> Schedule {
        Schedule(
            self.rows
                .iter()
                .map(|row| Template {
                    outcome: row
                        .details
                        .as_ref()
                        .map(|a| a[0].state.read(cx).value().trim().to_string())
                        .unwrap_or_default(),
                    validation: row
                        .details
                        .as_ref()
                        .map(|a| a[1].state.read(cx).value().trim().to_string())
                        .unwrap_or_default(),
                    url: row
                        .details
                        .as_ref()
                        .map(|a| a[2].state.read(cx).value().trim().to_string())
                        .unwrap_or_default(),
                    name: row.name.state.read(cx).value().trim().to_string(),
                    minutes: row.minutes.state.read(cx).value().parse().unwrap_or(0),
                    frequency: row.frequency,
                    days: row.days,
                })
                .collect(),
        )
    }
    fn save(&mut self, fill: bool, cx: &mut Context<Self>) {
        let Some(original) = &self.original else { return };
        let draft = self.draft(cx);
        let doc = self.doc.read(cx);
        let result = draft
            .validate()
            .and_then(|_| doc.store().save_routine(self.routine, &draft, original).map_err(|e| e.to_string()));
        if let Err(message) = result {
            self.error = Some(message);
            cx.notify();
            return;
        }
        if doc.pristine() {
            // An untouched date has no file and will pick up the new defaults on reopen.
            self.doc.update(cx, |doc, cx| doc.reload(cx));
        } else if fill && let Some(plan) = doc.plan() {
            if self.routine == Routine::Tasks {
                self.doc.update(cx, |doc, cx| doc.edit(cx, |plan| draft.fill_tasks(plan)));
                self.close(cx);
                return;
            }
            let missing = draft.missing(plan.date, &plan.meetings);
            if !missing.is_empty() {
                self.doc.update(cx, |doc, cx| doc.edit(cx, |plan| plan.meetings.extend(missing)));
            }
        }
        self.close(cx);
    }
}

impl Editor {
    fn recurrence(&self, index: usize, template: &Template, cx: &mut Context<Self>) -> gpui_kit::Div {
        let tasks = self.routine == Routine::Tasks;
        let noun = if tasks { tr("tarefa", "task") } else { tr("reunião", "meeting") };
        let p = Palette::of(cx);
        let row = &self.rows[index];
        let key = row.key;
        let n = index + 1;
        let monthly = row.frequency != Frequency::Weekly;
        let mut frequency = div().flex().flex_wrap().items_center().gap(px(6.));
        for (which, text) in [tr("Semanal", "Weekly"), tr("Mensal", "Monthly")].into_iter().enumerate() {
            let on = monthly == (which == 1);
            frequency = frequency.child(
                button(
                    (if tasks { "task-frequency" } else { "frequency" }, key * 2 + which),
                    format!("{text} · {noun} {n}"),
                    if on { Kind::Selected } else { Kind::Secondary },
                    cx,
                )
                .toggled(on)
                .h(px(28.))
                .px(px(10.))
                .child(label(None, text))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if on {
                        return;
                    }
                    let weekday = this.doc.read(cx).date().weekday().to_monday_zero_offset() as usize;
                    if let Some(row) = this.rows.iter_mut().find(|r| r.key == key) {
                        let before = (row.frequency, row.days);
                        if let Some((frequency, days)) = row.alternate {
                            row.frequency = frequency;
                            row.days = days;
                        } else {
                            row.frequency = if which == 1 { Frequency::First } else { Frequency::Weekly };
                            if which == 1 && row.days.iter().filter(|v| **v).count() != 1 {
                                row.days = [false; 7];
                                row.days[weekday] = true;
                            }
                        }
                        row.alternate = Some(before);
                    }
                    cx.notify();
                })),
            );
        }
        let mut ordinal = div().flex().flex_wrap().gap(px(4.));
        if monthly {
            for (i, (value, text)) in [
                (Frequency::First, tr("1ª", "1st")),
                (Frequency::Second, tr("2ª", "2nd")),
                (Frequency::Third, tr("3ª", "3rd")),
                (Frequency::Fourth, tr("4ª", "4th")),
                (Frequency::Fifth, tr("5ª", "5th")),
                (Frequency::Last, tr("Última", "Last")),
            ]
            .into_iter()
            .enumerate()
            {
                let on = row.frequency == value;
                ordinal = ordinal.child(
                    button(
                        (if tasks { "task-ordinal" } else { "ordinal" }, key * 6 + i),
                        planner_core::trf!("{text} ocorrência · {noun} {n}", "{text} occurrence · {noun} {n}"),
                        if on { Kind::Selected } else { Kind::Secondary },
                        cx,
                    )
                    .toggled(on)
                    .h(px(28.))
                    .px(px(8.))
                    .child(label(None, text))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(row) = this.rows.iter_mut().find(|r| r.key == key) {
                            row.frequency = value
                        }
                        cx.notify()
                    })),
                );
            }
        }
        let upcoming = template
            .upcoming(self.doc.read(cx).date())
            .take(3)
            .map(|d| {
                format!(
                    "{} {}",
                    weekday_labels()[d.weekday().to_monday_zero_offset() as usize],
                    d.strftime(tr("%d/%m", "%m/%d"))
                )
            })
            .collect::<Vec<_>>();
        let preview = if upcoming.is_empty() {
            tr("Selecione um dia", "Select a day").into()
        } else {
            planner_core::trf!("Próximas datas · {}", "Upcoming dates · {}", upcoming.join("  ·  "))
        };
        let mut days = div().flex().flex_wrap().gap(px(4.));
        for (day, text) in weekday_labels().iter().copied().enumerate() {
            let on = row.days[day];
            days = days.child(
                button(
                    (if tasks { "task-weekday" } else { "weekday" }, key * 7 + day),
                    format!("{text} · {noun} {n}"),
                    if on { Kind::Selected } else { Kind::Secondary },
                    cx,
                )
                .toggled(on)
                .px(px(8.))
                .h(px(28.))
                .child(label(None, text))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(row) = this.rows.iter_mut().find(|r| r.key == key) {
                        if monthly {
                            row.days = [false; 7];
                            row.days[day] = true;
                        } else {
                            row.days[day] = !row.days[day]
                        }
                    }
                    cx.notify();
                })),
            );
        }
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(frequency)
            .when(monthly, |el| el.child(ordinal))
            .child(days)
            .child(div().text_size(px(12.)).text_color(p.muted).child(preview))
    }
}

impl Editor {
    pub fn is_open(&self) -> bool {
        self.original.is_some()
    }
}

impl Render for Editor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tasks = self.routine == Routine::Tasks;
        if self.language != language() {
            self.language = language();
            for row in &self.rows {
                row.name.placeholder(name_placeholder(tasks), window, cx);
                if let Some(fields) = &row.details {
                    for (field, placeholder) in fields.iter().zip(detail_placeholders()) {
                        field.placeholder(placeholder, window, cx);
                    }
                }
            }
        }
        let heading = if tasks {
            tr("Tarefas recorrentes", "Recurring tasks")
        } else {
            tr("Reuniões recorrentes", "Recurring meetings")
        };

        let p = Palette::of(cx);
        let error = self
            .error
            .clone()
            .map(|text| div().text_size(px(13.)).text_color(p.danger.fg).child(text));
        let base = div().w_full().flex().flex_col().gap(px(8.)).mb(px(8.));
        if self.original.is_none()
            && let Some(saved) = &self.listed
        {
            let edit = text_button(
                if tasks { "task-weekly-open" } else { "weekly-open" },
                None,
                tr("Editar", "Edit"),
                Kind::Secondary,
                cx,
            )
            .accessibility_label(planner_core::trf!("Editar: {heading}", "Edit: {heading}"))
            .h(px(28.))
            .on_click(cx.listener(|this, _, window, cx| this.open(window, cx)));
            let empty = saved.0.is_empty().then(|| {
                div()
                    .py(px(10.))
                    .border_t_1()
                    .border_color(p.line)
                    .text_size(px(13.))
                    .text_color(p.muted)
                    .child(if tasks {
                        tr("Nenhuma tarefa recorrente.", "No recurring tasks.")
                    } else {
                        tr("Nenhuma reunião recorrente.", "No recurring meetings.")
                    })
            });
            let items = saved.0.iter().map(|item| {
                div()
                    .py(px(10.))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .border_t_1()
                    .border_color(p.line)
                    .text_size(px(13.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::MEDIUM)
                            .child(item.name.clone()),
                    )
                    .child(div().flex_none().text_color(p.muted).child(format!(
                        "{} · {}",
                        repeats(item),
                        planner_core::clock::fmt_minutes(item.minutes)
                    )))
            });
            return div()
                .w_full()
                .flex()
                .flex_col()
                .child(
                    div()
                        .pb(px(10.))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.))
                        .child(div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child(heading))
                        .child(edit),
                )
                .children(empty)
                .children(items.collect::<Vec<_>>())
                .children(error);
        }
        if self.original.is_none() {
            return base
                .child(
                    div().flex().child(
                        button(if tasks { "task-weekly-open" } else { "weekly-open" }, heading, Kind::Ghost, cx)
                            .h(px(28.))
                            .px(px(6.))
                            .ml(px(-6.))
                            .text_color(p.accented.fg)
                            .child(label(Some(if tasks { "tab-todo" } else { "tab-plan" }), heading))
                            .on_click(cx.listener(|this, _, window, cx| this.open(window, cx))),
                    ),
                )
                .children(error);
        }
        let doc = self.doc.read(cx);
        let draft = self.draft(cx);
        let missing = doc.plan().filter(|_| !doc.pristine()).map_or(0, |plan| {
            if tasks {
                draft.missing_tasks(plan).len()
            } else {
                draft.missing(plan.date, &plan.meetings).len()
            }
        });
        let date = doc.date().strftime(tr("%d/%m", "%m/%d")).to_string();
        // The longest label on one line, in either language.
        let term = px(if language() == Language::En { 128. } else { 74. });
        let mut panel = card(cx)
            .flex()
            .flex_col()
            .mb(px(8.))
            .py(px(14.))
            .gap(px(12.))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(15.))
                    .child(heading),
            )
            .child(div().text_size(px(13.)).text_color(p.muted).child(
                if tasks {tr("Escolha os dias e a duração em minutos. Cada novo plano começa com a tarefa em aberto. Resultado, validação e link são opcionais.", "Choose the days and duration in minutes. The task starts open in each new plan. Outcome, validation, and link are optional.")} else {tr("Escolha os dias e a duração em minutos. A rotina preenche novos planos. Alterar uma reunião no plano só afeta aquele dia.", "Choose the days and duration in minutes. Your routine fills in new plans. Editing a meeting in the plan only affects that day.")},
            ));
        for (index, row) in self.rows.iter().enumerate() {
            let key = row.key;
            let n = index + 1;
            panel = panel.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .when(index > 0, |el| el.pt(px(12.)).border_t_1().border_color(p.line))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                div().min_w_0().flex_1().child(
                                    Input::new(&row.name.state)
                                        .bg(p.field)
                                        .text_size(px(13.))
                                        .aria_label(planner_core::trf!("Nome da recorrência {n}", "Name of recurrence {n}")),
                                ),
                            )
                            .child(
                                div().w(px(68.)).child(
                                    Input::new(&row.minutes.state)
                                        .bg(p.field)
                                        .text_size(px(13.))
                                        .aria_label(planner_core::trf!("Minutos da recorrência {n}", "Minutes for recurrence {n}")),
                                ),
                            )
                            .child(div().text_size(px(13.)).text_color(p.muted).child("min"))
                            .child(
                                icon_button(
                                    (if tasks { "task-weekly-remove" } else { "weekly-remove" }, key),
                                    "x",
                                    tr("Remover recorrência", "Remove recurrence"),
                                    Kind::Danger,
                                    cx,
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.rows.retain(|r| r.key != key);
                                    cx.notify();
                                })),
                            ),
                    )
                    .child(self.recurrence(index, &draft.0[index], cx))
                    .when_some(row.details.as_ref(), |mut panel, fields| {
                        for (field, title) in
                            fields
                                .iter()
                                .zip([tr("Fim do dia", "End-of-day outcome"), tr("Validação", "Validation"), "Link"])
                        {
                            panel =
                                panel.child(
                                    div()
                                        .w_full()
                                        .flex()
                                        .gap(px(8.))
                                        .items_center()
                                        .child(div().flex_none().w(term).text_color(p.muted).text_size(px(13.)).child(title))
                                        .child(
                                            div().min_w_0().flex_1().child(
                                                Input::new(&field.state)
                                                    .bg(p.field)
                                                    .text_size(px(13.))
                                                    .aria_label(planner_core::trf!(
                                                        "{title} da tarefa recorrente {n}",
                                                        "{title} for recurring task {n}"
                                                    )),
                                            ),
                                        ),
                                );
                        }
                        panel
                    }),
            );
        }
        panel
            .child(
                div().flex().child(
                    button(
                        if tasks { "task-weekly-add" } else { "weekly-add" },
                        tr("Adicionar recorrência", "Add recurrence"),
                        Kind::Ghost,
                        cx,
                    )
                    .ml(px(-12.))
                    .child(label(Some("plus"), tr("Adicionar recorrência", "Add recurrence")))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.add(
                            &Template {
                                name: String::new(),
                                frequency: Frequency::Weekly,
                                minutes: 30,
                                outcome: String::new(),
                                validation: String::new(),
                                url: String::new(),
                                days: if this.routine == Routine::Tasks {
                                    let mut days = [false; 7];
                                    days[this.doc.read(cx).date().weekday().to_monday_zero_offset() as usize] = true;
                                    days
                                } else {
                                    WORKDAYS
                                },
                            },
                            window,
                            cx,
                        );
                        if let Some(row) = this.rows.last() {
                            row.name.focus(window, cx)
                        }
                        cx.notify();
                    })),
                ),
            )
            .when(tasks && self.rows.is_empty(), |panel| {
                panel.child(
                    div().flex().child(
                        button(
                            "inventory-preset",
                            tr("Exemplo: Conferir inventário", "Example: Check inventory"),
                            Kind::Secondary,
                            cx,
                        )
                        .child(label(
                            Some("plus"),
                            tr("Exemplo: Conferir inventário · seg", "Example: Check inventory · Mon"),
                        ))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.add(
                                &Template {
                                    name: tr("Conferir inventário", "Check inventory").into(),
                                    frequency: Frequency::Weekly,
                                    minutes: 30,
                                    days: [true, false, false, false, false, false, false],
                                    url: String::new(),
                                    outcome: tr(
                                        "Divergências registradas na planilha de estoque",
                                        "Discrepancies recorded in the stock spreadsheet",
                                    )
                                    .into(),
                                    validation: tr(
                                        "Comparar as contagens com a planilha de estoque",
                                        "Compare the counts with the stock spreadsheet",
                                    )
                                    .into(),
                                },
                                window,
                                cx,
                            );
                            cx.notify()
                        })),
                    ),
                )
            })
            .when(!tasks && self.rows.is_empty(), |panel| {
                panel.child(tr("Novos planos começarão sem reuniões.", "New plans will start without meetings."))
            })
            .children(error)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.))
                    .child(
                        button(
                            if tasks { "task-weekly-save" } else { "weekly-save" },
                            tr("Salvar rotina", "Save routine"),
                            Kind::Primary,
                            cx,
                        )
                        .child(label(None, tr("Salvar rotina", "Save routine")))
                        .on_click(cx.listener(|this, _, _, cx| this.save(false, cx))),
                    )
                    .when(missing > 0, |bar| {
                        bar.child(
                            button(
                                if tasks { "task-weekly-fill" } else { "weekly-fill" },
                                tr("Salvar e adicionar ao plano", "Save and add to plan"),
                                Kind::Secondary,
                                cx,
                            )
                            .child(label(
                                None,
                                planner_core::trf!("Salvar e adicionar {missing} em {date}", "Save and add {missing} on {date}"),
                            ))
                            .on_click(cx.listener(|this, _, _, cx| this.save(true, cx))),
                        )
                    })
                    .child(
                        button(
                            if tasks { "task-weekly-cancel" } else { "weekly-cancel" },
                            tr("Cancelar", "Cancel"),
                            Kind::Ghost,
                            cx,
                        )
                        .child(label(None, tr("Cancelar", "Cancel")))
                        .on_click(cx.listener(|this, _, _, cx| this.close(cx))),
                    ),
            )
    }
}
