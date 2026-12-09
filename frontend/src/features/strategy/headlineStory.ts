import type { StrategiesResponse, StrategyEntry, StrategyHeadline, StrategyParams } from "../../api/strategyTypes";
import { formatPercent, plural } from "../../lib/format";
import type { Money } from "../../lib/money";
import { formatDuration, formatMonth } from "../../lib/objectives";
import { gapText, pathClassName, requiredText } from "./strategyStory";

/*
 * Valor e Tempo de cada caminho (decisão do dono 1, 2026-12-09): o Valor é
 * quanto falta investir à vista naquele caminho, pela previsão; o Tempo,
 * quando chega aportando o de hoje. Na renda, o objetivo conta pelo recebido
 * (12 meses fechados): o Tempo principal é "chega pelo recebido em …", e a
 * data da previsão vem menor, com nome. Com prazo, o aporte por mês até ele
 * aparece menor, ao lado. No patrimônio, o capital é o mesmo em todo caminho:
 * o par aparece uma vez, com o motivo escrito.
 */

/** Um caminho na faixa: os números de Valor e Tempo, ou o motivo de não haver conta. */
export type HeadlineRow =
  | { entry: StrategyEntry; headline: StrategyHeadline; capital: number; months: number | null }
  | { entry: StrategyEntry; reason: string };

const income = (data: Pick<StrategiesResponse, "kind">) => data.kind === "monthly_income";

/** O Tempo principal de um caminho, em meses: pelo recebido na renda, pela previsão no valor. */
export function headlineMonths(headline: StrategyHeadline, data: Pick<StrategiesResponse, "kind">): number | null {
  if (income(data)) return headline.received?.months ?? null;
  return headline.time?.today.months ?? null;
}

/** Os caminhos da faixa, na ordem fixa do quadro; quem não fecha leva o motivo (a linha nunca some). */
export function headlineRows(data: StrategiesResponse): HeadlineRow[] {
  return data.strategies.map((entry) => {
    const headline = entry.headline;
    if (entry.gap) return { entry, reason: gapText(entry.gap) };
    if (!headline || headline.capital === null) return { entry, reason: "sem conta para este caminho" };
    return { entry, headline, capital: headline.capital, months: headlineMonths(headline, data) };
  });
}

/** O par que vale para todos os caminhos (patrimônio): o mesmo capital e o mesmo prazo em cada um que fecha. */
export type HeadlinePair = { headline: StrategyHeadline; count: number };

/**
 * Patrimônio total: a conta usa a rentabilidade das premissas, não a dos
 * ativos, e todo caminho pede o mesmo capital e chega no mesmo mês. Comparar
 * barras iguais é caso degenerado: o par sobe para uma linha só. Na renda e
 * no valor numa classe os caminhos diferem, e a faixa fica por caminho.
 */
export function samePair(data: StrategiesResponse): HeadlinePair | null {
  if (data.kind !== "net_worth") return null;
  const closing = headlineRows(data).filter((r): r is Extract<HeadlineRow, { headline: StrategyHeadline }> => "headline" in r);
  const [first] = closing;
  if (!first) return null;
  const same = closing.every((r) => Math.abs(r.capital - first.capital) < 0.005 && r.months === first.months);
  return same ? { headline: first.headline, count: closing.length } : null;
}

/** "8 meses", "2 anos e 9 meses": a duração curta do Tempo. */
export function monthsShort(months: number): string {
  if (months <= 0) return "já chegou";
  return months <= 24 ? `${months} ${plural(months, ["mês", "meses"])}` : formatDuration(months);
}

/** O nome da coluna do Valor, pelo tipo de objetivo. */
export function valueLabel(data: Pick<StrategiesResponse, "kind" | "asset_class">): string {
  if (data.kind === "class_value" && data.asset_class) return `Capital até ${pathClassName(data.asset_class)} chegar à meta`;
  return income(data) ? "Capital para a meta" : "Falta investir";
}

/** O nome da coluna do Tempo: na renda, pelo recebido. */
export function timeLabel(data: Pick<StrategiesResponse, "kind">): string {
  return income(data) ? "Chega pelo recebido" : "Chega aportando o de hoje";
}

/** O nome da coluna do aporte até o prazo, só com prazo: "Aporte por mês até dez/2029". */
export function deadlineLabel(data: Pick<StrategiesResponse, "deadline" | "deadline_passed">): string | null {
  return data.deadline && !data.deadline_passed ? `Aporte por mês até ${formatMonth(data.deadline)}` : null;
}

/** Embaixo do Valor: na renda, "12 meses: R$ 8.807,12" (a outra base); no valor, "à vista". */
export function valueDetail(entry: Pick<StrategyEntry, "capital_12m">, data: Pick<StrategiesResponse, "kind">, money: Money): string {
  return income(data) && entry.capital_12m !== null ? `12 meses: ${money.brl(entry.capital_12m)}` : "à vista";
}

/**
 * "faixa nov/2037 a nov/2042": a faixa da previsão, do otimista ao pessimista.
 * O pessimista que não chega em 100 anos vem `null` e a frase diz; sem o
 * otimista (o base também não chegaria), nada.
 */
function rangeOf(headline: StrategyHeadline): string | null {
  const from = headline.time?.today.from;
  const to = headline.time?.today.to;
  if (!from || from === to) return null;
  if (!to) return `faixa a partir de ${formatMonth(from)}; o pessimista não chega em 100 anos`;
  return `faixa ${formatMonth(from)} a ${formatMonth(to)}`;
}

/**
 * Embaixo do Tempo. Na renda: "pelo recebido em fev/2029 · previsão dos ativos
 * em fev/2028" (a previsão com nome, menor). No valor: "nov/2039 · faixa
 * nov/2037 a nov/2042".
 */
export function timeDetail(headline: StrategyHeadline, data: Pick<StrategiesResponse, "kind">): string {
  const forecast = headline.time ? formatMonth(headline.time.today.date) : null;
  if (income(data)) {
    const received = headline.received ? `pelo recebido em ${formatMonth(headline.received.date)}` : "o recebido não chega no horizonte";
    return forecast ? `${received} · previsão dos ativos em ${forecast}` : received;
  }
  if (!forecast) return "não chega no horizonte";
  const range = rangeOf(headline);
  return range ? `${forecast} · ${range}` : forecast;
}

/** O Tempo principal escrito: a duração, ou o motivo de não haver data. */
export function timeMain(months: number | null): string {
  return months === null ? "não chega" : monthsShort(months);
}

/** O aporte até o prazo de um caminho, já escrito (o mesmo texto do quadro). */
export function deadlineText(entry: Pick<StrategyEntry, "required_note">, headline: StrategyHeadline, money: Money): string {
  return requiredText(headline.deadline_monthly, entry.required_note, money);
}

/** A legenda da faixa: a base, o aporte e o que as barras e o traço medem. */
export function stripCaption(data: Pick<StrategiesResponse, "kind" | "monthly_contribution">, money: Money): string {
  const lead = income(data)
    ? "Capital à vista pela média de até 5 anos; o tempo conta pelo recebido (12 meses fechados)"
    : "Capital à vista; o tempo, no cenário base";
  return `${lead}, aportando ${money.brl(data.monthly_contribution)} por mês. Barras na mesma escala; o traço é a faixa da previsão, do otimista ao pessimista.`;
}

/** A rentabilidade das premissas, a do "e se" marcado como premissa. */
function premiseRate(data: Pick<StrategiesResponse, "sensitivity">): number | null {
  return data.sensitivity.find((row) => row.premise)?.rate_percent ?? null;
}

/** Por que o par é um só no patrimônio (decisão do dono 1: o motivo escrito). */
export function pairReason(data: Pick<StrategiesResponse, "sensitivity">, count: number): string {
  const rate = premiseRate(data);
  const premise = rate === null ? "a rentabilidade das suas premissas" : `a rentabilidade das suas premissas (${formatPercent(rate, 2)} ao ano acima da inflação)`;
  return `Iguais nos ${count} caminhos: a conta usa ${premise}, não a dos ativos. Os caminhos mudam a renda, a meta da carteira e a concentração.`;
}

/** As cores do caminho: a da carteira na meta, a da classe no direcionado, listras nas várias classes. */
function pathColors(params: StrategyParams): string[] {
  if (params.kind === "balanced") return ["var(--series-portfolio)"];
  return params.classes.map((c) => `var(--c-${c.asset_class})`);
}

/** O preenchimento da barra: cor cheia, ou listras de 6 px com as cores das classes (o recurso do Aportar). */
export function pathFill(params: StrategyParams): string {
  const colors = pathColors(params);
  if (colors.length === 1) return colors[0] ?? "var(--text-muted)";
  const stops = colors.map((color, i) => `${color} ${i * 6}px ${(i + 1) * 6}px`);
  return `repeating-linear-gradient(135deg, ${stops.join(", ")})`;
}

/** Fração de 0 a 1 na escala comum (o maior valor da faixa ocupa o trilho). */
export function scaleOf(value: number | null, max: number): number {
  if (value === null || max <= 0) return 0;
  return Math.max(0, Math.min(1, value / max));
}

/** Meses de hoje até um `AAAA-MM` (para pôr a faixa da previsão na escala do Tempo). */
export function monthsUntil(from: string, to: string): number {
  const [fy, fm] = from.split("-").map(Number);
  const [ty, tm] = to.split("-").map(Number);
  return ((ty ?? 0) - (fy ?? 0)) * 12 + ((tm ?? 0) - (fm ?? 0));
}
