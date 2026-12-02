import type { AutoAnswer } from "../api/autoAnswersTypes";
import type { Asset, ChecklistQuestion } from "../api/types";

export type Answer = boolean | null;

/** As respostas automáticas de um ativo, por id da pergunta. */
export type AutoAnswers = Record<string, Pick<AutoAnswer, "answer">>;

/**
 * A resposta que conta numa pergunta (docs/respostas-automaticas.md): a da
 * pessoa vence sempre; a automática (Sim ou Não) só no branco.
 */
export function effectiveAnswer(id: string, answers: Record<string, Answer>, auto: AutoAnswers = {}): Answer {
  const mine = answers[id];
  if (typeof mine === "boolean") return mine;
  const data = auto[id]?.answer;
  return typeof data === "boolean" ? data : null;
}

/**
 * A mesma regra do backend (docs/api.md § Nota): cada sim soma 1, cada não
 * tira 1, pergunta sem resposta não conta — sem piso: vai de −N a +N (N =
 * respondidas). Só entram respostas de perguntas que ainda existem; a
 * automática entra onde a pessoa não respondeu.
 */
export function checklistScore(answers: Record<string, Answer>, questions: ChecklistQuestion[], auto: AutoAnswers = {}): number {
  let total = 0;
  for (const q of questions) {
    const answer = effectiveAnswer(q.id, answers, auto);
    if (answer === true) total += 1;
    else if (answer === false) total -= 1;
  }
  return total;
}

/** Quantas respondidas e de quem: "11 de 11 respondidas: 8 suas, 3 automáticas". */
export function answerOrigins(
  answers: Record<string, Answer>,
  questions: ChecklistQuestion[],
  auto: AutoAnswers = {},
): { mine: number; data: number; total: number } {
  let mine = 0;
  let data = 0;
  for (const q of questions) {
    if (typeof answers[q.id] === "boolean") mine += 1;
    else if (typeof auto[q.id]?.answer === "boolean") data += 1;
  }
  return { mine, data, total: questions.length };
}

type ScoreOf = Pick<Asset, "score" | "score_source">;

/**
 * O ativo nunca foi avaliado (sem checklist respondido e sem nota manual):
 * fica sem nota e fora do aporte. Não é o mesmo que nota 0, que recebe.
 */
export function isUnrated(asset: Pick<Asset, "score_source">): boolean {
  return asset.score_source === "none";
}

/** Avaliado com nota negativa: fica fora do aporte pela nota. */
export function hasNegativeScore(asset: ScoreOf): boolean {
  return !isUnrated(asset) && asset.score < 0;
}

/** Avaliado com nota ≥ 0: a nota dá a ele fatia no aporte (com preço). */
export function receivesByScore(asset: ScoreOf): boolean {
  return !isUnrated(asset) && asset.score >= 0;
}

/**
 * O peso da nota na fatia da classe (docs/alocacao.md, passo 4): nota ≥ 0
 * pesa nota + 1; negativa ou sem nota, 0 (fora do aporte).
 */
export function scoreWeight(asset: ScoreOf): number {
  return receivesByScore(asset) ? asset.score + 1 : 0;
}

export function answeredCount(answers: Record<string, Answer>, questions: ChecklistQuestion[], auto: AutoAnswers = {}): number {
  return questions.filter((q) => effectiveAnswer(q.id, answers, auto) !== null).length;
}

/** O que mudou entre o salvo e o rascunho, no formato do PATCH (`null` apaga). */
export function answersDiff(
  saved: Record<string, boolean>,
  draft: Record<string, Answer>,
): Record<string, Answer> | null {
  const diff: Record<string, Answer> = {};
  const ids = new Set([...Object.keys(saved), ...Object.keys(draft)]);
  for (const id of ids) {
    const before = id in saved ? saved[id] : null;
    const after = id in draft ? draft[id] : null;
    if ((before ?? null) !== (after ?? null)) diff[id] = after ?? null;
  }
  return Object.keys(diff).length ? diff : null;
}
