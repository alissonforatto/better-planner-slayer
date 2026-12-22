//! Deterministic checks that mirror the "strong" criteria in the bot's rubric.

use std::sync::LazyLock;

use regex::Regex;

use crate::clock::fmt_minutes;
use crate::plan::{Entry, Plan, RowId, Status};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Warn,
    Error,
}

/// The input that fixes a check, so the UI can show the problem under it and jump to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Field {
    Greeting,
    Title,
    Url,
    Timebox,
    EndState,
    Validation,
    Risk,
    Status,
    Note,
    Next,
    Learning,
}

/// One unmet criterion. Meeting every criterion is an empty list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Check {
    pub severity: Severity,
    pub text: String,
    pub field: Option<Field>,
    pub entry: Option<RowId>,
}

/// Everything between a plan and "ready to paste".
#[derive(Clone, Debug, Default)]
pub struct Pending {
    pub general: Vec<Check>,
    pub items: Vec<(RowId, Vec<Check>)>,
}

impl Pending {
    /// General checks plus failing items (an item counts once).
    pub fn count(&self) -> usize {
        self.general.len() + self.items.len()
    }
    pub fn worst(&self) -> Option<Severity> {
        self.general
            .iter()
            .chain(self.items.iter().flat_map(|(_, c)| c))
            .map(|c| c.severity)
            .max()
    }
    pub fn of(&self, id: RowId) -> &[Check] {
        self.items.iter().find(|(e, _)| *e == id).map_or(&[], |(_, c)| c)
    }
}

macro_rules! regex {
    ($name:ident, $pattern:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($pattern).expect("valid pattern"));
    };
}

regex!(
    ACTIVITY_ONLY,
    r"(?i)^(verificar|investigar|olhar|continuar|acompanhar|trabalhar|ver|analisar|revisar|ajudar|estudar|checar|conferir|seguir|check|investigate|continue|review|verify|work on|look into|analyze|help)\b"
);
regex!(
    STATUS_STATEMENT,
    r"(?i)\b(estou|adicionei|enviei|identifiquei|fiz|ainda não|aguardando|tenho que|preciso|I am|I added|I sent|I found|I did|still waiting|waiting for|I need to)\b"
);
regex!(
    VAGUE_OUTCOME,
    r"(?i)^(ok|feito|pronto|concluído|resolvido|sem problemas|tudo certo|done|ready|completed|resolved|no issues|all good)\.?$"
);
regex!(
    DELIVERABLE_HINT,
    r"(?i)([A-Z][A-Z0-9]+-[0-9]+|\bPR\b|pull request|ticket|deploy|branch|repo|change request|\bCR\b|doc|e2e|prod|test)"
);
regex!(
    DEPENDENCY,
    r"(?i)\b(depende|aguard|aprovação|bloque|esperando|pendente de|depends on|waiting for|approval|blocked|pending)"
);
regex!(PLAN_WORD, r"(?i)\b(planejamento|plano|planning|plan)\b");
regex!(EVIDENCE, r"(?i)https?://|[A-Z]+-[0-9]+|PR|merge|deploy");

fn check(severity: Severity, field: Option<Field>, entry: Option<RowId>, text: impl Into<String>) -> Check {
    Check {
        severity,
        text: text.into(),
        field,
        entry,
    }
}

/// Blank items yield nothing: no verdict until the owner starts.
pub fn check_item(entry: &Entry) -> Vec<Check> {
    use Severity::{Error, Warn};
    let item = &entry.item;
    let mut out = Vec::new();
    if item.is_blank() {
        return out;
    }
    let mut add = |severity, field, text: &str| out.push(check(severity, Some(field), Some(entry.id), text));

    if item.title.trim().is_empty() {
        add(Error, Field::Title, crate::i18n::tr("Sem título.", "Missing title."));
    }
    if item.url.trim().is_empty() && !DELIVERABLE_HINT.is_match(&item.title) {
        add(
            Warn,
            Field::Url,
            crate::i18n::tr(
                "Sem ticket/PR/link: nomeie o entregável concreto.",
                "Name a concrete deliverable or add a ticket, PR, or link.",
            ),
        );
    }
    let end = item.end_state.trim();
    if end.is_empty() {
        add(
            Error,
            Field::EndState,
            crate::i18n::tr(
                "Falta o 'Fim do dia' (estado final esperado hoje).",
                "Missing 'End of day' (the expected outcome for today).",
            ),
        );
    } else {
        if ACTIVITY_ONLY.is_match(end) && end.split_whitespace().count() < 8 {
            add(
                Warn,
                Field::EndState,
                crate::i18n::tr(
                    "'Fim do dia' descreve uma atividade, não um resultado.",
                    "'End of day' describes an activity instead of an outcome.",
                ),
            );
        }
        if STATUS_STATEMENT.is_match(end) {
            add(
                Warn,
                Field::EndState,
                crate::i18n::tr(
                    "'Fim do dia' parece status/espera; escreva o resultado (e o plano B se não acontecer).",
                    "'End of day' reads like a status update. Describe the outcome and a fallback.",
                ),
            );
        }
        if VAGUE_OUTCOME.is_match(end) {
            add(
                Warn,
                Field::EndState,
                crate::i18n::tr("'Fim do dia' vago demais para verificar.", "'End of day' is too vague to verify."),
            );
        }
    }
    if item.validation.trim().is_empty() {
        add(
            Error,
            Field::Validation,
            crate::i18n::tr(
                "Falta 'Validação' (como alguém confere amanhã).",
                "Missing 'Validation' (how someone can verify the outcome tomorrow).",
            ),
        );
    }
    if item.timebox_min == 0 {
        add(Error, Field::Timebox, crate::i18n::tr("Falta timebox.", "Missing timebox."));
    }
    if DEPENDENCY.is_match(&format!("{} {}", item.end_state, item.already_done)) && item.risk.trim().is_empty() {
        add(
            Warn,
            Field::Risk,
            crate::i18n::tr(
                "Menciona dependência mas não preenche 'Dependência/risco'.",
                "Fill in 'Dependency/risk' for the dependency you mentioned.",
            ),
        );
    }
    out
}

pub fn check_plan(plan: &Plan) -> Pending {
    use Severity::{Error, Warn};
    let mut general = Vec::new();
    let mut add = |severity, field, text: String| general.push(check(severity, field, None, text));

    if !PLAN_WORD.is_match(&plan.greeting) {
        add(
            Error,
            Some(Field::Greeting),
            crate::i18n::tr(
                "A saudação precisa conter 'planejamento' para o bot detectar o plano.",
                "Include 'planning' in the greeting to identify this as a plan.",
            )
            .into(),
        );
    }
    let total = plan.totals().day();
    if total > 9 * 60 {
        add(
            Warn,
            None,
            crate::trf!(
                "Total de {}: não cabe em um dia de trabalho.",
                "A total of {} exceeds a workday.",
                fmt_minutes(total)
            ),
        );
    } else if total > 0 && total < 6 * 60 {
        add(
            Warn,
            None,
            crate::trf!(
                "Total de {}: sobra tempo sem plano (ok se for intencional).",
                "A total of {} leaves some time unplanned (fine if intentional).",
                fmt_minutes(total)
            ),
        );
    }
    if plan.entries.len() > 6 {
        add(
            Warn,
            None,
            crate::i18n::tr(
                "Muitos itens: priorize e corte o que não cabe hoje.",
                "Too many items. Prioritize what fits today.",
            )
            .into(),
        );
    }
    if !plan.entries.iter().any(|e| e.item.is_posted()) {
        add(
            Error,
            None,
            crate::i18n::tr(
                "Nenhum item no plano: adicione ao menos um item de trabalho.",
                "Add at least one work item to the plan.",
            )
            .into(),
        );
    }

    let items = plan
        .entries
        .iter()
        .map(|e| (e.id, check_item(e)))
        .filter(|(_, checks)| !checks.is_empty())
        .collect();
    Pending { general, items }
}

/// Shortens a title at a word boundary. Lengths are UTF-16 units, as the web app counts them.
fn clip(title: &str, max: usize) -> String {
    let title = title.trim();
    let mut units = 0;
    let overflow = title.char_indices().find(|(_, c)| {
        units += c.len_utf16();
        units > max
    });
    let Some((end, _)) = overflow else { return title.into() };
    let cut = &title[..end];
    let cut = match cut.rfind(' ') {
        Some(at) if cut[..at].encode_utf16().count() > max / 2 => &cut[..at],
        _ => cut,
    };
    format!("{}…", cut.trim_end())
}

pub fn check_review(plan: &Plan) -> Vec<Check> {
    use Severity::{Error, Warn};
    if plan.titled().next().is_none() {
        return vec![check(
            Error,
            None,
            None,
            crate::i18n::tr(
                "Nenhum item com título no plano: não há o que revisar.",
                "Add a title to at least one plan item before reviewing.",
            ),
        )];
    }
    let mut out = Vec::new();
    for (index, entry) in plan.titled() {
        let name = format!("{}. {}", index + 1, clip(&entry.item.title, 40));
        let review = &entry.review;
        let found = match review.status {
            Status::Unset => Some((Error, Field::Status, crate::i18n::tr("sem status.", "no status."))),
            Status::Partial | Status::NotDone if review.note.trim().is_empty() || review.next.trim().is_empty() => {
                let field = if review.note.trim().is_empty() { Field::Note } else { Field::Next };
                Some((
                    Warn,
                    field,
                    crate::i18n::tr(
                        "diga o que mudou, por quê, e o próximo passo.",
                        "describe what changed, why, and the next step.",
                    ),
                ))
            }
            Status::Done if !EVIDENCE.is_match(&review.note) => Some((
                Warn,
                Field::Note,
                crate::i18n::tr(
                    "adicione a evidência (link do PR/ticket/deploy).",
                    "add evidence (a PR, ticket, or deployment link).",
                ),
            )),
            _ => None,
        };
        if let Some((severity, field, text)) = found {
            out.push(check(severity, Some(field), Some(entry.id), format!("{name}: {text}")));
        }
    }
    let deviated = plan
        .entries
        .iter()
        .any(|e| matches!(e.review.status, Status::Partial | Status::NotDone));
    if deviated && plan.learning.trim().is_empty() {
        out.push(check(
            Warn,
            Some(Field::Learning),
            None,
            crate::i18n::tr(
                "Houve desvio: adicione um aprendizado para o próximo plano.",
                "The plan changed. Add a lesson to carry into the next plan.",
            ),
        ));
    }
    out
}

/// A local approximation of the team rubric, independent of previous grades or completion.
pub struct BotReport {
    pub quality: crate::repo::Quality,
    pub feedback: Vec<Check>,
}

regex!(PLACEHOLDER, r"(?i)^\s*(asd[asdf]*|test[e]?|tbd|todo|xxx+|\?+|\.\.\.)\s*$");
regex!(
    GENERIC_WORK,
    r"(?i)^\s*(review prs?|revisar prs?|suporte|ajudar|reuniões|continuar|investigar|investigar ticket|trabalhar|dar suporte|help people|continue working|investigate ticket|tarefas gerais)\s*[.!]?\s*$"
);
regex!(
    ARTIFACT,
    r"(?i)\b(planilha|inventário|relatório|diagnóstico|dashboard|módulo|bug|endpoint|tela|api|contrato|decisão|proposta|migração|teste|reprodução|correção|evidências?|spreadsheet|inventory|report|diagnosis|module|screen|decision|proposal|migration|reproduction|fix|evidence)\b"
);

pub fn bot_report(plan: &Plan, pending: &Pending) -> BotReport {
    use crate::repo::Quality;
    let mut feedback = Vec::new();
    let mut concrete = 0;
    let mut posted = 0;
    for (index, entry) in plan.entries.iter().enumerate() {
        let item = &entry.item;
        if !item.is_posted() {
            continue;
        }
        posted += 1;
        let issues = pending.of(entry.id);
        let misses = |field| issues.iter().any(|c| c.field == Some(field));
        let mut advise = |field, tip: &str| {
            feedback.push(check(
                Severity::Warn,
                Some(field),
                Some(entry.id),
                format!("Item {} · {tip}", index + 1),
            ))
        };
        let named = !item.url.trim().is_empty()
            || ARTIFACT.is_match(&item.end_state)
            || (!GENERIC_WORK.is_match(&item.title)
                && (DELIVERABLE_HINT.is_match(&item.title)
                    || ARTIFACT.is_match(&item.title)
                    || item.title.split_whitespace().count() >= 3));
        if item.title.trim().is_empty() || PLACEHOLDER.is_match(&item.title) || !named {
            advise(
                Field::Title,
                crate::i18n::tr(
                    "Nomeie o entregável, como a planilha ou o PR a revisar.",
                    "Name the deliverable, such as the spreadsheet or PR to review.",
                ),
            );
        } else {
            concrete += 1;
        }
        if PLACEHOLDER.is_match(&item.end_state)
            || misses(Field::EndState)
            || item.end_state.split_whitespace().count() < 2
            || GENERIC_WORK.is_match(&item.end_state)
        {
            advise(
                Field::EndState,
                crate::i18n::tr(
                    "Descreva o resultado esperado, além da atividade.",
                    "Describe the expected outcome as well as the activity.",
                ),
            );
        }
        if PLACEHOLDER.is_match(&item.validation)
            || misses(Field::Validation)
            || VAGUE_OUTCOME.is_match(item.validation.trim())
            || GENERIC_WORK.is_match(&item.validation)
        {
            advise(
                Field::Validation,
                crate::i18n::tr(
                    "Indique como conferir o resultado, por exemplo um teste ou uma comparação.",
                    "Explain how to verify the outcome, for example with a test or comparison.",
                ),
            );
        }
        if misses(Field::Timebox) {
            advise(
                Field::Timebox,
                crate::i18n::tr(
                    "Estime quanto tempo vai dedicar à tarefa.",
                    "Estimate how much time you will spend on the task.",
                ),
            );
        }
        if misses(Field::Risk) {
            advise(
                Field::Risk,
                crate::i18n::tr(
                    "Registre a dependência e uma alternativa se houver atraso.",
                    "Record the dependency and a fallback in case of delays.",
                ),
            );
        }
    }
    let quality = if concrete == 0
        || concrete * 2 < posted
        || (posted > 0
            && plan
                .entries
                .iter()
                .filter(|e| e.item.is_posted())
                .all(|e| e.item.end_state.trim().is_empty() && e.item.validation.trim().is_empty()))
    {
        Quality::Weak
    } else if feedback.is_empty() {
        Quality::Strong
    } else {
        Quality::Adequate
    };
    if posted == 0 {
        feedback.push(check(
            Severity::Error,
            None,
            None,
            crate::i18n::tr(
                "Inclua pelo menos uma entrega além das reuniões.",
                "Include at least one deliverable alongside your meetings.",
            ),
        ));
    }
    if pending.general.iter().any(|c| c.field == Some(Field::Greeting)) {
        feedback.push(check(
            Severity::Error,
            Some(Field::Greeting),
            None,
            crate::i18n::tr(
                "Inclua “planejamento” na saudação para facilitar a identificação pelo bot.",
                "Include “planning” in the greeting to identify this as a plan.",
            ),
        ));
    }
    BotReport { quality, feedback }
}
