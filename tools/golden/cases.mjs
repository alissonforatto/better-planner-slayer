// Synthetic plans that reach every branch of the old renderer and rubric checks. No real plan data belongs here.
const item = (o = {}) => ({ title: "", url: "", timeboxMin: 0, carryOver: false, alreadyDone: "", endState: "", validation: "", risk: "", ...o });
const rev = (o = {}) => ({ status: "unset", note: "", next: "", ...o });
const plan = (items, o = {}) => ({
  date: "2026-03-10",
  greeting: "Pessoal, bom dia! Segue meu planejamento para hoje, em ordem de prioridade:",
  items,
  meetings: [{ name: "Daily", minutes: 30 }],
  review: { items: [], unplanned: "", learning: "" },
  ...o,
});
const strong = item({ title: "ABC-123: exportar relatório", url: "https://example.com/browse/ABC-123?a=1&b=\"2\"", timeboxMin: 150, endState: "PR aberto com o `export.rs` e testes verdes", validation: "CI verde no PR" });
const carry = item({ title: "Migrar deploy (fase 2)", url: "example.com/pr/9", timeboxMin: 60, carryOver: true, alreadyDone: "fase 1 em prod", endState: "Se aprovado até 14h: em produção; se não, runbook revisado", validation: "página <status> & log\nsegunda linha", risk: "depende do time de infra" });

export const cases = {
  empty: plan([item()]),
  no_items: plan([], { meetings: [] }),
  strong: plan([strong]),
  full: plan([strong, carry, item({ endState: "só resultado" }), item()], { meetings: [{ name: "Daily", minutes: 30 }, { name: " Refinement ", minutes: 75 }, { name: "", minutes: 15 }, { name: "1:1", minutes: 0 }] }),
  bad_links: plan([item({ title: "Link inválido", url: "http://", timeboxMin: 30, endState: "x", validation: "y" }), item({ title: "", url: "https://example.com/a_(b)", endState: "sem título", timeboxMin: 45 }), item({ title: "Com [colchetes] e *asteriscos*", url: "HTTPS://Example.com/x", endState: "ok" })]),
  greeting_bad: plan([strong], { greeting: "  Bom dia\ntime & cia  " }),
  greeting_blank: plan([strong], { greeting: "   " }),
  activity: plan([item({ title: "olhar logs", endState: "Investigar o erro", validation: "a", timeboxMin: 15 }), item({ title: "T", endState: "Investigar o erro e publicar um documento com causa, evidência e correção", validation: "a", timeboxMin: 15 }), item({ title: "T", endState: "estou aguardando aprovação", validation: "a", timeboxMin: 15 }), item({ title: "T", endState: "Pronto.", validation: "a", timeboxMin: 15 }), item({ title: "T", alreadyDone: "bloqueado por acesso", endState: "acesso liberado", validation: "a", timeboxMin: 15 })]),
  too_much: plan(Array.from({ length: 7 }, (_, i) => ({ ...strong, title: `ABC-${i}` }))),
  meetings_only: plan([], { meetings: [{ name: "Planning", minutes: 120 }] }),
  review_mixed: plan([strong, carry, item({ title: "Uma tarefa com um título bem longo que precisa ser cortado no meio" }), item({ title: "Sem status" })], {
    review: {
      items: [rev({ status: "done", note: "PR #12 com merge" }), rev({ status: "partial", note: "faltou o deploy", next: "deploy amanhã 10h" }), rev({ status: "not_done", next: "remarcar" }), rev()],
      unplanned: "incidente, 1h",
      learning: "reservar folga",
    },
  }),
  review_no_evidence: plan([strong, carry], { reviewHeading: "  Fechamento do dia: ", review: { items: [rev({ status: "done", note: "feito" }), rev({ status: "not_done" })], unplanned: "", learning: "" } }),
  review_done: plan([strong], { reviewHeading: "", review: { items: [rev({ status: "done", note: "https://example.com/pr/1", next: "ignorado" })], unplanned: "", learning: "" } }),
  review_tail_only: plan([strong], { review: { items: [rev()], unplanned: "suporte\nao time", learning: "" } }),
  review_long_word: plan([item({ title: "Supercalifragilisticexpialidocious_supercalifragilistic" })], { review: { items: [rev({ status: "partial" })], unplanned: "", learning: "" } }),
  progress: plan([strong, carry, item({ title: "Excluído" }), item({ title: "Nada" }), item({ title: "Só nota" })], {
    updateHeading: "Parcial:",
    review: {
      items: [
        rev({ status: "done", subtasks: [{ id: "a", title: " escrever testes ", done: true }, { id: "b", title: "abrir PR", done: false }, { id: "c", title: "  ", done: false }], progressNote: " quase lá " }),
        rev({ status: "partial" }),
        rev({ status: "done", excludeFromUpdate: true }),
        rev(),
        rev({ progressNote: "aguardando `CR`" }),
      ],
      unplanned: "",
      learning: "",
    },
  }),
  crlf: plan([item({ title: "CR/LF", url: "", timeboxMin: 120, endState: "linha 1\r\nlinha 2", validation: "tab\te \"aspas\"" })]),
};
