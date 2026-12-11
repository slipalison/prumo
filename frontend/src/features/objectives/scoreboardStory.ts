import type { BenchmarkObjective, BenchmarkWindow } from "../../api/benchmarkTypes";
import type { NeedResponse, Objective, Projection, Required } from "../../api/objectivesTypes";
import { formatPercent, formatSignedPercent, plural } from "../../lib/format";
import type { Money } from "../../lib/money";
import { formatMonth, shortDate, targetText } from "../../lib/objectives";
import { benchmarkSummary, indexLabel, mainWindow, objectiveTarget, verdictWord, windowLabel, windowPhrase } from "./benchmarkStory";
import { deadlineRelation, forecastAhead, monthNumber, pageSummary, receivedPercent, requiredValue } from "./needStory";

/*
 * O placar de Objetivos (frente C, 2026-12-09): uma linha por objetivo em
 * andamento, com quanto falta, quando chega, o aporte para o prazo e o
 * andamento, para responder "como estou em cada um?" antes de qualquer
 * rolagem. As faixas embaixo continuam inteiras; o placar só junta o número de
 * cada uma. Na renda, tudo sai do **recebido** (decisão do dono, 2026-12-04):
 * a previsão aparece com o nome, e nada diz que a meta chegou antes de o
 * recebido chegar.
 */

/**
 * O subtítulo do placar. Na renda, quanto falta e o andamento saem do
 * recebido; o recebido só tem data quando a previsão já cobre a meta. Antes
 * disso, "Quando chega" mostra a previsão com o nome (revisão do designer, I9).
 */
export const SCOREBOARD_SUBTITLE =
  "Uma linha por objetivo em andamento. Na renda, quanto falta e o andamento saem do recebido; quando chega mostra a previsão, com o nome, até o recebido ter data. Tocar no nome leva até a faixa dele; as faixas abaixo seguem a ordem do placar.";

/** Uma célula do placar: o número e, embaixo, a base dele. */
export type ScoreCell = { figure: string; note: string | null };

/** O andamento de um objetivo de valor: a fração da meta (0 a 100 na barra) e o texto. */
export type ScoreProgress = { percent: number; text: string; note: string | null };

/** O `id` da faixa de um objetivo: o placar leva até ela. */
export function bandAnchor(id: string): string {
  return `objetivo-${id}`;
}

/** O título-conclusão do placar: os prazos e, havendo, os índices. */
export function scoreboardHeading(objectives: readonly Objective[], benchmarks: readonly BenchmarkObjective[]): string {
  const active = objectives.filter((o) => o.status === "active");
  const withDeadline = active.some((o) => o.target_date);
  const lead = withDeadline ? pageSummary(objectives) : `${active.length} ${plural(active.length, ["objetivo", "objetivos"])} em andamento, nenhum com prazo.`;
  const indexes = benchmarkSummary(benchmarks.filter((o) => o.status === "active"));
  if (active.length === 0) return indexes;
  return indexes ? `${lead} ${indexes}` : lead;
}

/** A linha de baixo do nome: a meta e o prazo, como no cabeçalho da faixa. */
export function scoreTarget(objective: Objective, money: Money): string {
  const deadline = objective.target_date ? `prazo ${formatMonth(objective.target_date)}` : "sem prazo";
  return `Meta de ${targetText(objective, money)} · ${deadline}`;
}

/** Quanto falta: em reais de hoje; na renda, pelo recebido nos 12 meses fechados, no modo da meta. */
export function scoreMissing(objective: Objective, money: Money): ScoreCell {
  const lacking = money.brl(Math.max(objective.missing, 0));
  if (objective.kind !== "monthly_income") return { figure: lacking, note: "em reais de hoje" };
  if (objective.income_mode === "floor") {
    const nothing = objective.income_received_closed === null;
    return { figure: `${lacking} no menor mês`, note: nothing ? "pelo recebido: nada nos 12 meses fechados" : "pelo menor mês recebido nos 12 meses fechados" };
  }
  return { figure: `${lacking} por mês`, note: "pelo recebido nos 12 meses fechados" };
}

/** O andamento: a fração da meta; na renda, a do recebido, mesmo quando a faixa mostra a estimativa. */
export function scoreProgress(objective: Objective): ScoreProgress {
  if (objective.kind !== "monthly_income") return { percent: objective.percent, text: formatPercent(objective.percent, 1), note: null };
  const percent = receivedPercent(objective);
  return { percent, text: formatPercent(percent, 1), note: "pelo recebido" };
}

/** A data do cenário base, em reais de hoje, e a distância até o prazo quando há. */
function projectionCell(projection: Projection, deadline: string | null): ScoreCell {
  const relation = projection.state === "eta" && projection.month && deadline ? deadlineRelation(projection.month, deadline) : null;
  return { figure: shortDate(projection), note: relation ? `cenário base, ${relation}` : "cenário base, em reais de hoje" };
}

/**
 * Na renda com a previsão abaixo da meta, o recebido ainda não tem data: a
 * célula mostra a previsão com o nome no próprio número ("Previsão: dez/2027")
 * e diz que o recebido chega depois (revisão do designer, I9). A data nunca
 * aparece sozinha, como se fosse a chegada da meta.
 */
function forecastCell(projection: Projection, deadline: string | null): ScoreCell {
  const relation = projection.state === "eta" && projection.month && deadline ? deadlineRelation(projection.month, deadline) : null;
  const lead = relation ? `pelos ativos, ${relation}` : "pelos ativos";
  return { figure: `Previsão: ${shortDate(projection)}`, note: `${lead}; o recebido chega depois, quando os 12 meses fechados cobrirem a meta` };
}

/**
 * Quando chega. Na renda com a previsão já acima da meta, a data é a do
 * recebido só com os ativos de hoje; sem ela, o placar diz que espera o
 * recebido. Abaixo, a data é a da previsão, com o nome no número.
 */
export function scoreWhen(objective: Objective): ScoreCell {
  const projection = objective.scenarios?.base.today ?? objective.projection;
  if (objective.kind !== "monthly_income") return projectionCell(projection, objective.target_date);
  if (!forecastAhead(objective)) return forecastCell(projection, objective.target_date);
  const eta = objective.received_eta;
  if (eta?.month) return { figure: formatMonth(eta.month), note: "pelo recebido, só com os ativos de hoje" };
  if (eta?.month_12m) return { figure: formatMonth(eta.month_12m), note: "pelo recebido, se repetir os 12 meses" };
  return { figure: "Espera o recebido", note: "a previsão dos ativos de hoje já cobre a meta" };
}

/**
 * Os meses de hoje até a data que "Quando chega" escreve, o número que ordena
 * a coluna (a pessoa confere lendo a data): já chegou vale 0; a data do base,
 * ou na renda a do recebido quando a previsão já cobre a meta; sem data
 * ("não chega", "Espera o recebido"), nada, e vai para o fim.
 */
export function whenMonths(objective: Objective, today: string): number | null {
  const months = (month: string | null | undefined) => {
    const at = monthNumber(month);
    const now = monthNumber(today);
    return at === null || now === null ? null : Math.max(at - now, 0);
  };
  if (forecastAhead(objective)) return months(objective.received_eta?.month ?? objective.received_eta?.month_12m);
  const projection = objective.scenarios?.base.today ?? objective.projection;
  if (projection.state === "reached") return 0;
  return projection.state === "eta" ? months(projection.month) : null;
}

/** O estado da conta do prazo, como a faixa a pede (a mesma consulta, sem prazo "só para ver"). */
export type NeedState = { data: NeedResponse | undefined; failed: boolean };

/** O que a conta do prazo deu, antes do texto: o aporte do base, ou por que não há número. */
type DeadlineFigure =
  | { kind: "no_deadline" }
  | { kind: "covered" }
  | { kind: "failed" }
  | { kind: "loading" }
  | { kind: "passed" }
  | { kind: "no_count" }
  | { kind: "required"; required: Required };

function deadlineFigure(objective: Objective, need: NeedState): DeadlineFigure {
  if (!objective.target_date) return { kind: "no_deadline" };
  if (forecastAhead(objective)) return { kind: "covered" };
  if (need.failed) return { kind: "failed" };
  if (!need.data) return { kind: "loading" };
  if (need.data.deadline_passed) return { kind: "passed" };
  const required = need.data.required_contribution?.base.today;
  return required ? { kind: "required", required } : { kind: "no_count" };
}

/** Para o prazo: o aporte por mês do cenário base, em reais de hoje, até o prazo guardado. */
export function scoreDeadline(objective: Objective, need: NeedState, money: Money): ScoreCell {
  const saved = objective.target_date ?? "";
  const until = `até ${formatMonth(saved)}`;
  const figure = deadlineFigure(objective, need);
  switch (figure.kind) {
    case "no_deadline":
      return { figure: "sem prazo", note: null };
    case "covered":
      return { figure: "sem aporte novo", note: `${until}: a previsão já cobre a meta; falta o recebido` };
    case "failed":
      return { figure: "sem conta", note: "a conta do prazo não respondeu" };
    case "loading":
      return { figure: "calculando…", note: until };
    case "passed":
      return { figure: "o prazo passou", note: `era ${formatMonth(saved)}` };
    case "no_count":
      return { figure: "sem conta", note: until };
    case "required": {
      const value = requiredValue(figure.required, money);
      const perMonth = figure.required.amount !== null && figure.required.amount > 0;
      return { figure: perMonth ? `${value} por mês` : value, note: `${until}, cenário base` };
    }
  }
}

/**
 * O número que ordena "Para o prazo", da mesma conta da célula: o aporte por
 * mês; "sem aporte novo" vale zero; sem prazo, sem conta, calculando ou prazo
 * que passou não têm número e vão para o fim.
 */
export function deadlineAmount(objective: Objective, need: NeedState): number | null {
  const figure = deadlineFigure(objective, need);
  if (figure.kind === "covered") return 0;
  if (figure.kind !== "required" || figure.required.amount === null) return null;
  return Math.max(figure.required.amount, 0);
}

/** As colunas de um objetivo "ganhar de um índice": objetivo de estado, sem data nem meta em reais. */
export type IndexScore = { target: string; missing: ScoreCell; when: ScoreCell; deadline: ScoreCell; progress: ScoreCell; verdict: BenchmarkWindow["verdict"] };

/** O placar da janela principal, o empate para frente e as janelas acima. */
export function indexScore(objective: BenchmarkObjective): IndexScore {
  const target = `Alvo de ${objectiveTarget(objective)} · janela principal: ${windowLabel(objective.main_window).toLowerCase()}`;
  const when: ScoreCell = { figure: "sem data", note: "objetivo de estado, medido por janela" };
  const main = mainWindow(objective);
  const scored = objective.windows.filter((w) => w.state === "scored" && w.verdict !== null);
  const above = scored.filter((w) => w.verdict === "above").length;
  const progress: ScoreCell =
    scored.length === 0
      ? { figure: "sem placar", note: null }
      : { figure: `${above} de ${scored.length} ${plural(scored.length, ["janela", "janelas"])}`, note: "acima do alvo" };
  if (main?.state !== "scored" || main.verdict === null || main.excess_percent === null) {
    return { target, missing: { figure: "sem placar", note: "na janela principal" }, when, deadline: { figure: "sem conta", note: "sem placar na janela principal" }, progress, verdict: null };
  }
  const missing: ScoreCell = { figure: `${verdictWord(main.verdict)}: ${formatSignedPercent(main.excess_percent, 2)}`, note: windowPhrase(main.window) };
  const deadline: ScoreCell =
    main.catch_up_12m_percent === null
      ? { figure: "sem conta para frente", note: `não existe projeção pública do ${indexLabel(objective.index_code)}` }
      : { figure: formatSignedPercent(main.catch_up_12m_percent, 2), note: "para empatar em 12 meses" };
  return { target, missing, when, deadline, progress, verdict: main.verdict };
}

/** A linha das conquistas, embaixo do placar. */
export function conquestsLine(count: number): string {
  return `${count} ${plural(count, ["conquista", "conquistas"])}, no fim da página`;
}
