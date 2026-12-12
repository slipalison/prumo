import type { HistoryBucket, HistoryGrouping, HistoryInterval } from "../../api/incomeHistoryTypes";
import type { IncomeEstimate, IncomeLastPayment, IncomeMonth, IncomePayer, IncomeSummary } from "../../api/incomeTypes";
import type { IncomeProjection } from "../../api/projectionTypes";
import { isoDay, isoMonthLabel } from "../../lib/dates";
import { formatPercent, plural } from "../../lib/format";
import { INTERVAL_MONTHS, intervalStart, OTHERS_GROUP, segmentsOf, shiftMonth, type Series } from "../../lib/incomeHistory";
import type { Money } from "../../lib/money";
import { direction, relationWord } from "../../lib/story";
import { reachedGoalSince, yearBefore, type RollingPoint } from "../../lib/incomeRolling";

/*
 * Os títulos-conclusão da Renda (docs/design.md, "Gráficos e números"). Cada
 * um é uma regra pura sobre o dado da tela; todo R$ passa pelos formatadores da
 * tela (`Money`), então com o olho fechado o título sai com a máscara. O
 * percentual e a contagem ficam: proporção não é patrimônio.
 */

const capitalize = (text: string) => text.charAt(0).toUpperCase() + text.slice(1);

// ------------------------------------------------------------ topo da tela

/**
 * A resposta da tela, sob a pergunta "Quanto sua carteira paga?": quanto entrou
 * em 12 meses (o recebido, o fato) e, com meta, quanto disso é a meta. Na meta
 * pelo piso, a frase diz o menor mês, que é o que a meta mede. Sem nada
 * recebido, a frase diz que o número é a estimativa.
 */
export function incomeAnswer(summary: Pick<IncomeSummary, "total_12m" | "monthly_average" | "goal" | "estimate">, money: Money): string {
  const { goal } = summary;
  const target = goal ? money.compact(goal.target) : "";
  const share = goal ? formatPercent(goal.percent, 0) : "";
  if (summary.total_12m > 0) {
    const lead = `Em 12 meses entraram ${money.compact(summary.total_12m)} (${money.compact(summary.monthly_average)} por mês, em média)`;
    if (!goal) return `${lead}.`;
    if (goal.basis === "estimate") return `${lead}; pela estimativa, a carteira de hoje chega a ${share} da meta de ${target} por mês.`;
    if (goal.mode === "floor") return `${lead}; o menor mês, ${money.compact(goal.current_monthly)}, ficou em ${share} da meta de ${target}.`;
    return `${lead}: ${share} da meta de ${target} por mês.`;
  }
  if (summary.estimate.monthly > 0) {
    const lead = `Nenhum provento recebido em 12 meses; pela estimativa, a carteira de hoje paga ~${money.compact(summary.estimate.monthly)} por mês`;
    return goal ? `${lead}: ${share} da meta de ${target}.` : `${lead}.`;
  }
  return "Nenhum provento recebido em 12 meses.";
}

// ------------------------------------------------------------ histórico (a página)

/**
 * A resposta da página Renda › Histórico, sob a pergunta "Como a renda
 * evoluiu?": desde quando o livro tem provento, quanto entrou ao todo e o ano
 * que mais rendeu (o de hoje, se for ele, "até aqui": ainda está pela metade).
 * Não repete o título das barras, que compara os últimos 12 meses. Sem
 * provento no livro, `undefined` (a página diz o que fazer).
 */
export function historyAnswer(summary: Pick<IncomeSummary, "years" | "today">, money: Money): string | undefined {
  const years = summary.years.filter((y) => y.total > 0).sort((a, b) => a.year - b.year);
  const first = years[0];
  if (!first) return undefined;
  const total = years.reduce((sum, y) => sum + y.total, 0);
  const current = Number(summary.today.slice(0, 4));
  if (years.length === 1) {
    const span = first.year === current ? `Em ${first.year}, até aqui,` : `Em ${first.year}`;
    return `${span} entraram ${money.compact(total)}: é o único ano com provento no livro.`;
  }
  const top = years.reduce((best, y) => (y.total > best.total ? y : best), first);
  const topText = top.year === current ? `${top.year}, até aqui` : String(top.year);
  return `Desde ${first.year} entraram ${money.compact(total)}; o ano de mais renda foi ${topText}, com ${money.compact(top.total)}.`;
}

// ------------------------------------------------------------ mês a mês

/** Os meses fechados: antes do mês de hoje (o de hoje ainda recebe e tem o a receber). */
export function closedMonths(months: readonly IncomeMonth[], today: string): IncomeMonth[] {
  const current = today.slice(0, 7);
  return months.filter((m) => m.month < current);
}

/** Os meses fechados em que o recebido chegou à meta. */
export function monthsAtGoal(months: readonly IncomeMonth[], today: string, goal: number): Set<string> {
  return new Set(closedMonths(months, today).filter((m) => m.received >= goal).map((m) => m.month));
}

/** O maior e o menor mês fechado (o primeiro deles, no empate). */
export function monthRange(months: readonly IncomeMonth[], today: string): { min: IncomeMonth; max: IncomeMonth } | null {
  const closed = closedMonths(months, today);
  const first = closed[0];
  if (!first) return null;
  let min = first;
  let max = first;
  for (const m of closed) {
    if (m.received < min.received) min = m;
    if (m.received > max.received) max = m;
  }
  return { min, max };
}

function goalTitle(reached: number, total: number, goal: string): string {
  if (total === 1) return reached === 1 ? `O único mês fechado chegou à meta de ${goal}` : `O único mês fechado não chegou à meta de ${goal}`;
  if (reached === total) return `Todos os ${total} meses fechados chegaram à meta de ${goal}`;
  if (reached === 0) return `Nenhum dos ${total} meses fechados chegou à meta de ${goal}`;
  return `${reached} dos ${total} meses fechados ${plural(reached, ["chegou", "chegaram"])} à meta de ${goal}`;
}

/**
 * O título do "Mês a mês": com meta, em quantos meses fechados o recebido
 * chegou a ela ("5 dos 11 meses fechados chegaram à meta de R$ 500,00"); sem
 * meta, quantos ficaram sem provento ou, se nenhum, de quanto a quanto a renda
 * variou. Sem mês fechado, só o que o gráfico é.
 */
export function monthlyTitle(months: readonly IncomeMonth[], today: string, goal: number | null, money: Money): string {
  const closed = closedMonths(months, today);
  const total = closed.length;
  if (total === 0) return "Renda por mês";
  if (closed.every((m) => m.received <= 0)) {
    return total === 1 ? "O único mês fechado ficou sem provento" : `Nenhum provento nos ${total} meses fechados`;
  }
  if (goal !== null && goal > 0) {
    return goalTitle(closed.filter((m) => m.received >= goal).length, total, money.compact(goal));
  }
  const empty = closed.filter((m) => m.received <= 0).length;
  if (empty > 0) {
    return `${empty} dos ${total} meses fechados ${plural(empty, ["ficou", "ficaram"])} sem provento`;
  }
  const range = monthRange(months, today);
  if (!range || total === 1) return `A renda foi de ${money.compact(closed[0]?.received ?? 0)} no mês fechado`;
  return `A renda foi de ${money.compact(range.min.received)} a ${money.compact(range.max.received)} por mês nos ${total} meses fechados`;
}

/** O que o gráfico mede, sob o título: "Proventos líquidos por mês, de dez/2025 a nov/2026". */
export function monthlySubtitle(months: readonly IncomeMonth[]): string {
  const first = months[0];
  const last = months.at(-1);
  if (!first || !last) return "Proventos líquidos por mês";
  return `Proventos líquidos por mês, de ${isoMonthLabel(first.month)} a ${isoMonthLabel(last.month)}`;
}

// ------------------------------------------------------------ quem pagou

/**
 * O título de "Quem pagou": o maior pagador e a parte dele na renda de 12
 * meses; quando os três maiores passam de metade (e há mais que três), a parte
 * deles junto, que é a concentração.
 */
export function payersTitle(payers: readonly Pick<IncomePayer, "label" | "percent">[]): string {
  const [top, second, third] = payers;
  if (!top) return "Quem pagou";
  if (payers.length === 1) return `${top.label} pagou toda a renda dos últimos 12 meses`;
  const head = `${top.label} pagou ${formatPercent(top.percent)} da renda dos últimos 12 meses`;
  if (payers.length > 3 && second && third) {
    const three = top.percent + second.percent + third.percent;
    if (three > 50) return `${head}; os três maiores, ${formatPercent(three)}`;
  }
  return head;
}

// ------------------------------------------------------------ estimativa

/** A estimativa ainda não tem nenhum ativo: o histórico chega em segundo plano. */
export function estimateUnavailable(estimate: Pick<IncomeEstimate, "assets" | "missing">): boolean {
  return estimate.assets.length === 0 && estimate.missing.length > 0;
}

/**
 * O título da estimativa é o próprio número, menor que o recebido do topo e
 * sempre com o "~" (o painel leva a etiqueta "estimativa" ao lado).
 */
export function estimateTitle(estimate: Pick<IncomeEstimate, "monthly" | "assets" | "missing">, money: Money): string {
  if (estimateUnavailable(estimate)) return "Estimativa da carteira de hoje";
  if (estimate.monthly <= 0) return "Nenhuma renda estimada com a carteira de hoje";
  return `~${money.compact(estimate.monthly)} por mês com a carteira de hoje`;
}

/** O que a estimativa mede: líquida do IR retido e, quando difere, o bruto. */
export function estimateSubtitle(estimate: Pick<IncomeEstimate, "monthly" | "monthly_gross">, money: Money): string {
  const base = "Por mês, líquido do IR retido na fonte";
  return estimate.monthly_gross === estimate.monthly ? base : `${base}; bruto ~${money.brl(estimate.monthly_gross)}`;
}

/** O nome da coluna do valor de um pagamento, na folha da estimativa. */
export const LAST_PAYMENT_LABEL = "Último, por cota";

/** O nome da coluna da soma do ano, na folha: nunca só "Por cota", que se lê como o valor de cada pagamento. */
export const PER_UNIT_12M_LABEL = "Por cota em 12 meses";

/**
 * Quando foi o último pagamento, embaixo do valor: "pago em 14/11", "a pagar
 * em 15/12"; sem data de pagamento, a data com ("data com 31/10, pagamento a
 * definir") ou, na fonte que só diz a data ex (Yahoo), ela ("data ex 20/10").
 */
export function lastPaymentWhen(last: IncomeLastPayment, today: string): string {
  if (last.pay_date) return last.pay_date <= today ? `pago em ${isoDay(last.pay_date)}` : `a pagar em ${isoDay(last.pay_date)}`;
  if (last.record_date) return `data com ${isoDay(last.record_date)}, pagamento a definir`;
  return `data ex ${isoDay(last.ex_date)}`;
}

// ------------------------------------------------------------ renda projetada

type ProjectionStoryData = Pick<IncomeProjection, "totals" | "premises" | "assets" | "months">;

/**
 * O título da projeção é o cenário base, sempre com a palavra "cenário": o
 * total do horizonte e a média por mês. Sem ativo com estimativa, só o nome.
 */
export function projectionTitle(data: ProjectionStoryData, money: Money): string {
  if (data.assets.length === 0) return "Renda projetada";
  const horizon = data.premises.horizon_months;
  return `Cenário base: ${money.compact(data.totals.base)} em ${horizon} meses, ${money.compact(data.totals.base / horizon)} por mês em média`;
}

/** O que o gráfico mede e de quando a quando, e os outros dois cenários (a faixa). */
export function projectionSubtitle(data: ProjectionStoryData, money: Money): string | undefined {
  const first = data.months[0];
  const last = data.months.at(-1);
  if (data.assets.length === 0 || !first || !last) return undefined;
  return `Proventos líquidos por mês, de ${isoMonthLabel(first.month)} a ${isoMonthLabel(last.month)}. Pessimista: ${money.brl(data.totals.low)}; otimista: ${money.brl(data.totals.high)}.`;
}

/** O mês mais alto do cenário base (o primeiro, no empate); `null` sem renda. */
export function peakMonth(months: readonly { base: number }[]): number | null {
  let best: number | null = null;
  let top = 0;
  for (const [index, m] of months.entries()) {
    if (m.base > top) {
      best = index;
      top = m.base;
    }
  }
  return best;
}

/**
 * O "O seu número" da projeção (docs/design.md, "Como ler"): o que o cenário
 * base quer dizer perto da estimativa de hoje (a carteira de hoje, pelo que
 * cada cota pagou em 12 meses) e quanto a faixa abre por mês. Não repete o
 * título, que dá o total e a média. Sem ativo com estimativa, `undefined`.
 */
export function projectionReading(data: Pick<IncomeProjection, "totals" | "premises" | "assets" | "estimate_monthly">, money: Money): string | undefined {
  if (data.assets.length === 0) return undefined;
  const horizon = data.premises.horizon_months;
  const average = data.totals.base / horizon;
  const band = `entre o pessimista e o otimista, de ${money.brl(data.totals.low / horizon)} a ${money.brl(data.totals.high / horizon)} por mês`;
  const today = data.estimate_monthly;
  if (today <= 0) return `No cenário base, a carteira de hoje pagaria ${money.brl(average)} por mês em média; ${band}.`;
  const change = (average / today - 1) * 100;
  const reference = `da estimativa de hoje (${money.brl(today)} por mês)`;
  const lead =
    Math.abs(change) < CHANGE_EPSILON
      ? `No cenário base, a renda média por mês fica no nível ${reference}`
      : `No cenário base, a renda média por mês fica ${formatPercent(Math.abs(change), 0)} ${change > 0 ? "acima" : "abaixo"} ${reference}`;
  return `${lead}; ${band}.`;
}

// ------------------------------------------------------------ histórico

/** Uma janela de intervalos, do primeiro ao último início (`AAAA-MM`). */
export type Window = { first: string; last: string };

/**
 * As duas janelas de um ano que o título do histórico compara. Por mês, os 12
 * meses até o de hoje (a mesma janela do "Recebido em 12 meses") contra os 12
 * antes deles; por trimestre, semestre e ano, os intervalos fechados do último
 * ano (o de hoje ainda está pela metade) contra os do ano anterior.
 */
export function historyWindows(interval: HistoryInterval, today: string): { recent: Window; previous: Window } {
  const span = INTERVAL_MONTHS[interval];
  const current = intervalStart(today.slice(0, 7), interval);
  const last = interval === "month" ? current : shiftMonth(current, -span);
  const first = shiftMonth(last, span - 12);
  return { recent: { first, last }, previous: { first: shiftMonth(first, -12), last: shiftMonth(last, -12) } };
}

export const inWindow = (start: string, window: Window) => start >= window.first && start <= window.last;

/** Como a frase chama as janelas: "nos últimos 12 meses" e "dos 12 anteriores"; no ano, os anos. */
function windowWords(interval: HistoryInterval, recent: Window): { recent: string; previous: string; short: string; shortPrevious: string } {
  switch (interval) {
    case "month":
      return { recent: "nos últimos 12 meses", previous: "dos 12 anteriores", short: "Últimos 12 meses", shortPrevious: "12 anteriores" };
    case "quarter":
      return { recent: "nos 4 últimos trimestres fechados", previous: "dos 4 anteriores", short: "Últimos 4 trimestres", shortPrevious: "4 anteriores" };
    case "half_year":
      return { recent: "nos 2 últimos semestres fechados", previous: "dos 2 anteriores", short: "Últimos 2 semestres", shortPrevious: "2 anteriores" };
    case "year": {
      const year = Number(recent.first.slice(0, 4));
      return { recent: `em ${year}`, previous: `de ${year - 1}`, short: String(year), shortPrevious: String(year - 1) };
    }
  }
}

const UNIT_WORD: Record<Exclude<HistoryGrouping, "total">, string> = { class: "classe", segment: "segmento", asset: "pagador" };

/** Uma janela com a soma do recebido nela e o nome curto (o rótulo sobre as barras). */
export type Bracket = Window & { total: number; label: string };

export type HistoryStory = {
  title: string;
  /** Os intervalos que o título soma e compara: o recebido deles vai em dourado. Vazio quando o título não compara. */
  focus: ReadonlySet<string>;
  /** A janela recente e a anterior, com a soma escrita sobre as barras; `null` quando o título não compara. */
  brackets: { recent: Bracket; previous: Bracket } | null;
  /** O nome da marca dourada na legenda ("Últimos 12 meses"); `null` sem ela. */
  focusLabel: string | null;
};

type HistoryStoryInput = {
  /** O histórico inteiro, do primeiro provento ao intervalo de hoje (e o que vem depois). */
  all: readonly HistoryBucket[];
  /** Os intervalos à vista no período escolhido. */
  visible: readonly HistoryBucket[];
  series: readonly Series[];
  interval: HistoryInterval;
  grouping: HistoryGrouping;
  today: string;
};

const receivedIn = (buckets: readonly HistoryBucket[], window: Window) =>
  buckets.filter((b) => inWindow(b.start, window)).reduce((acc, b) => acc + b.received, 0);

/** A soma do recebido de cada série numa janela. */
function seriesReceived(buckets: readonly HistoryBucket[], series: readonly Series[], window: Window): Map<string, number> {
  const totals = new Map<string, number>(series.map((s) => [s.key, 0]));
  for (const bucket of buckets) {
    if (!inWindow(bucket.start, window)) continue;
    for (const segment of segmentsOf(bucket, series)) {
      totals.set(segment.series.key, (totals.get(segment.series.key) ?? 0) + segment.received);
    }
  }
  return totals;
}

/** Abaixo de meio ponto (em módulo), a renda ficou no mesmo nível: "18%" sai sem casa. */
export const CHANGE_EPSILON = 0.5;

const growth = (recent: number, previous: number) => ((recent - previous) / previous) * 100;

/**
 * Quanto a renda de uma janela mudou contra a anterior, em % ("+18" é 18%
 * acima). `null` sem a anterior ou com ela em zero (não há o que dividir).
 */
export function changePercent(recent: number, previous: number | null): number | null {
  return previous === null || previous <= 0 ? null : growth(recent, previous);
}

/** "18% acima dos 12 anteriores", "no mesmo nível de 2024". */
function changeText(recent: number, previous: number, words: string): string {
  const change = growth(recent, previous);
  const dir = direction(change, CHANGE_EPSILON);
  if (dir === "flat") return `no mesmo nível ${words}`;
  return `${formatPercent(Math.abs(change), 0)} ${relationWord(dir)} ${words}`;
}

const NO_FOCUS: ReadonlySet<string> = new Set();

/**
 * O título do histórico em barras: o recebido da janela recente contra a do
 * ano anterior ("Nos últimos 12 meses entraram R$ 4,6 mil, 18% acima dos 12
 * anteriores"), só quando as duas janelas estão à vista e o histórico chega até
 * a anterior; senão, só o recebido da recente. Agrupado, a frase é a do maior
 * grupo da janela recente ("Maior classe nos últimos 12 meses: FIIs, com…"),
 * e a cor fica com os grupos (sem dourado).
 */
export function historyStory({ all, visible, series, interval, grouping, today }: HistoryStoryInput, money: Money): HistoryStory {
  const empty = { focus: NO_FOCUS, brackets: null, focusLabel: null };
  const { recent, previous } = historyWindows(interval, today);
  const seriesStart = all[0]?.start;
  const visibleStart = visible[0]?.start;
  if (!seriesStart || !visibleStart || recent.last < seriesStart) {
    const sum = visible.reduce((acc, b) => acc + b.received + b.upcoming, 0);
    return { ...empty, title: `${money.compact(sum)} em proventos no período` };
  }
  const words = windowWords(interval, recent);
  const compares = seriesStart <= previous.first && visibleStart <= previous.first;

  if (grouping !== "total") {
    const now = seriesReceived(all, series, recent);
    const before = seriesReceived(all, series, previous);
    // "Outros" junta vários: só é o maior quando não há outro grupo com valor.
    const ranked = [...series].sort((a, b) => (now.get(b.key) ?? 0) - (now.get(a.key) ?? 0));
    const top = ranked.find((s) => s.key !== OTHERS_GROUP && (now.get(s.key) ?? 0) > 0) ?? ranked[0];
    const value = top ? (now.get(top.key) ?? 0) : 0;
    if (!top || value <= 0) return { ...empty, title: `Nenhum provento ${words.recent}` };
    const head = `Maior ${UNIT_WORD[grouping]} ${words.recent}: ${top.label}, com ${money.compact(value)}`;
    const prior = before.get(top.key) ?? 0;
    return { ...empty, title: compares && prior > 0 ? `${head}, ${changeText(value, prior, words.previous)}` : head };
  }

  const now = receivedIn(all, recent);
  const prior = receivedIn(all, previous);
  if (now <= 0) return { ...empty, title: `Nenhum provento ${words.recent}` };
  const head = `${capitalize(words.recent)} entraram ${money.compact(now)}`;
  if (!compares || prior <= 0) return { ...empty, title: head };
  return {
    title: `${head}, ${changeText(now, prior, words.previous)}`,
    focus: new Set(visible.filter((b) => inWindow(b.start, recent)).map((b) => b.start)),
    brackets: {
      recent: { ...recent, total: now, label: words.short },
      previous: { ...previous, total: prior, label: words.shortPrevious },
    },
    focusLabel: words.short,
  };
}

// ------------------------------------------------------------ 12 meses móveis

/**
 * O título da visão "12 meses móveis": a renda de 12 meses de hoje contra a de
 * um ano antes ("A renda de 12 meses cresceu 18% em um ano: de R$ 3,9 mil para
 * R$ 4,6 mil") e, com meta, onde ela está contra a meta × 12. Sem o ponto de um
 * ano atrás (o livro é mais novo que isso) ou com ele em zero, a frase diz só o
 * valor de hoje. Sem nenhuma janela completa, só o que o gráfico é.
 */
export function rollingTitle(points: readonly RollingPoint[], monthlyGoal: number | null, money: Money): string {
  const last = points.at(-1);
  if (!last) return "Renda de 12 meses, mês a mês";
  const before = yearBefore(points);
  const change = changePercent(last.total, before?.total ?? null);
  let head = `A renda de 12 meses é de ${money.compact(last.total)}`;
  if (before && change !== null) {
    const dir = direction(change, CHANGE_EPSILON);
    const span = `de ${money.compact(before.total)} para ${money.compact(last.total)}`;
    if (dir === "flat") head = `A renda de 12 meses ficou no mesmo nível em um ano: ${span}`;
    else head = `A renda de 12 meses ${dir === "up" ? "cresceu" : "caiu"} ${formatPercent(Math.abs(change), 0)} em um ano: ${span}`;
  } else if (before && last.total > 0) {
    head = `A renda de 12 meses foi de ${money.compact(0)} para ${money.compact(last.total)} em um ano`;
  }
  if (monthlyGoal === null || monthlyGoal <= 0) return head;
  const yearly = monthlyGoal * 12;
  const since = reachedGoalSince(points, yearly);
  if (since) return `${head}; está acima da meta de ${money.compact(yearly)} desde ${isoMonthLabel(since)}`;
  return `${head}; a meta pede ${money.compact(yearly)}`;
}

/** O que o gráfico mede, sob o título. */
export function rollingSubtitle(points: readonly RollingPoint[], context: string, monthlyGoal: number | null, money: Money): string {
  const first = points[0];
  const last = points.at(-1);
  if (!first || !last) return `Soma dos proventos dos 12 meses até cada mês, ${context}`;
  const goal = monthlyGoal && monthlyGoal > 0 ? `; a meta é ${money.compact(monthlyGoal)} por mês × 12` : "";
  return `Soma dos proventos recebidos nos 12 meses até cada mês, de ${isoMonthLabel(first.month)} a ${isoMonthLabel(last.month)}, ${context}${goal}`;
}
