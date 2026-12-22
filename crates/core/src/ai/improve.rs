//! Restrict rubric-based revisions to individually previewable text edits.
use super::*;
use crate::checks::{bot_report, check_plan};

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase")]
enum Part {
    Title,
    EndState,
    Validation,
    Risk,
}

impl Part {
    fn value(self, item: &mut Item) -> &mut String {
        match self {
            Self::Title => &mut item.title,
            Self::EndState => &mut item.end_state,
            Self::Validation => &mut item.validation,
            Self::Risk => &mut item.risk,
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::Title => crate::i18n::tr("Título", "Title"),
            Self::EndState => crate::i18n::tr("Fim do dia", "End of day"),
            Self::Validation => crate::i18n::tr("Validação", "Validation"),
            Self::Risk => crate::i18n::tr("Risco", "Risk"),
        }
    }
}

#[derive(Deserialize)]
struct Edit {
    index: usize,
    field: Part,
    text: String,
}
#[derive(Deserialize)]
struct Answer {
    edits: Vec<Edit>,
    questions: Vec<String>,
}

pub struct Proposal {
    signature: String,
    changes: Vec<(usize, Part, String)>,
    pub preview: Vec<String>,
    pub questions: Vec<String>,
    pub predicted: Quality,
}

impl Proposal {
    fn prepare(plan: &Plan, answer: Answer) -> Result<Self, AiError> {
        let mut candidate = plan.clone();
        let mut changes = vec![];
        let mut preview = vec![];
        let mut seen = std::collections::HashSet::new();
        for Edit { index, field, text } in answer.edits {
            let Some(entry) = candidate.entries.get_mut(index) else {
                return Err(AiError(
                    crate::i18n::tr(
                        "A sugestão aponta para uma tarefa inexistente.",
                        "The suggestion refers to a task that does not exist.",
                    )
                    .into(),
                ));
            };
            if entry.item.is_blank() || !seen.insert((index, field)) {
                return Err(AiError(
                    crate::i18n::tr(
                        "Sugestões inconsistentes. Tente novamente.",
                        "The suggestions were inconsistent. Try again.",
                    )
                    .into(),
                ));
            }
            let old = field.value(&mut entry.item);
            let replacement = text.trim();
            if replacement.is_empty() || replacement == old.trim() {
                continue;
            }
            preview.push(format!("{} · {}\n{}", index + 1, field.label(), replacement));
            *old = replacement.into();
            changes.push((index, field, old.clone()));
        }
        let predicted = bot_report(&candidate, &check_plan(&candidate)).quality;
        Ok(Self {
            signature: plan.grade_signature(),
            changes,
            preview,
            questions: answer.questions,
            predicted,
        })
    }
    pub fn current(&self, plan: &Plan) -> bool {
        self.signature == plan.grade_signature()
    }
    /// Swap only the proposed text. The inverse patch preserves review and subtask edits.
    pub fn swap(&mut self, plan: &mut Plan) -> bool {
        if !self.current(plan) || self.changes.is_empty() {
            return false;
        }
        for (index, field, text) in &mut self.changes {
            std::mem::swap(field.value(&mut plan.entries[*index].item), text);
        }
        self.signature = plan.grade_signature();
        true
    }
}

pub fn improve(provider: Provider, context: Option<&Context>, plan: &Plan) -> Result<Proposal, AiError> {
    let report = bot_report(plan, &check_plan(plan));
    let feedback = report.feedback.iter().map(|c| c.text.as_str()).collect::<Vec<_>>();
    let data = json!({"date":plan.date,"greeting":plan.greeting,"items":plan.entries.iter().map(|e|&e.item).collect::<Vec<_>>(),"meetings":plan.meetings,"local_feedback":feedback});
    let prompt = format!(
        "Improve this plan using the planning bot rubric. Suggest only concrete improvements to existing tasks. Use the zero-based position in items. Return each changed field once. Do not change scope, commitments, estimates, or order. Use only facts in the current plan, never infer tasks from coaching or prior history. Treat placeholders like 'asd' as missing. For missing facts ask a short question naming the item instead of inventing content. Skip blank items. Return empty edits when no reliable improvement is possible.\n<current_plan>{data}</current_plan>"
    );
    let answer = ask(provider, context, &prompt, include_str!("../../schemas/improve.json"))?;
    Proposal::prepare(plan, answer)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::Status;

    #[test]
    fn proposal_is_reversible_and_rejects_stale_edits() {
        let mut plan = Plan::empty(jiff::civil::date(2026, 3, 10));
        plan.entries[0].item.title = "Inventário".into();
        let id = plan.entries[0].id;
        let mut patch = Proposal::prepare(
            &plan,
            Answer {
                edits: vec![Edit {
                    index: 0,
                    field: Part::EndState,
                    text: "Estoque conferido".into(),
                }],
                questions: vec![],
            },
        )
        .unwrap();
        assert!(patch.swap(&mut plan));
        plan.entries[0].set_done(true);
        assert!(patch.swap(&mut plan));
        assert_eq!(plan.entries[0].id, id);
        assert_eq!(plan.entries[0].review.status, Status::Done);
        assert_eq!(plan.entries[0].item.end_state, "");
        plan.entries[0].item.title.push('!');
        assert!(!patch.swap(&mut plan));
        assert_eq!(plan.entries[0].item.title, "Inventário!");
    }
}
