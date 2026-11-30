import type {
  AssetRisk,
  CurvePoint,
  DiversificationWindow,
  Drawdown,
  Risk,
  RiskWindow,
} from "../../api/riskTypes";
import { isoDay } from "../../lib/dates";
import { formatPercent, formatQuantity, plural } from "../../lib/format";
import { formatCoefficient, formatVolatility, windowLabel } from "./riskFormat";

/*
 * Os títulos-conclusão do Risco (docs/design.md, "Gráficos e números"). Cada
 * um é uma regra pura sobre o dado da tela: fato com número e comparação,
 * nunca conselho (o risco é retrato do passado, não diz o que comprar).
 */

/**
 * Como a volatilidade da carteira se compara à do Ibovespa, pela razão
 * carteira ÷ Ibovespa: "menos da metade do" (< 0,5), "menos que o" (< 0,9),
 * "como o" (até 1,1), "mais que o" (< 2) e "N vezes o" daí para cima.
 */
export function volatilityRelation(portfolio: number, index: number): string | null {
  if (!Number.isFinite(portfolio) || !Number.isFinite(index) || index <= 0) return null;
  const ratio = portfolio / index;
  if (ratio < 0.5) return "menos da metade do";
  if (ratio < 0.9) return "menos que o";
  if (ratio <= 1.1) return "como o";
  if (ratio < 2) return "mais que o";
  return `${formatQuantity(Math.round(ratio * 10) / 10, true)} vezes o`;
}

/** "A carteira oscilou 8,4% ao ano, menos da metade do Ibovespa (17,9%)"; sem a carteira, `null`. */
function volatilitySentence(risk: Risk): string | null {
  const own = risk.portfolio?.volatility_percent;
  if (own == null) return null;
  const sentence = `a carteira oscilou ${formatVolatility(own)}`;
  const index = risk.benchmark;
  const vol = index?.volatility_percent;
  if (!index || vol == null) return sentence;
  const relation = volatilityRelation(own, vol);
  return relation ? `${sentence}, ${relation} ${index.label} (${formatPercent(vol, 1)})` : sentence;
}

/**
 * O título do risco × retorno: quanto a carteira oscilou contra o Ibovespa
 * ("A carteira oscilou 8,4% ao ano, menos da metade do Ibovespa (17,9%)").
 * Sem a volatilidade da carteira (histórico curto), só o que o gráfico é.
 */
export function riskReturnTitle(risk: Risk): string {
  const sentence = volatilitySentence(risk);
  if (sentence === null) return `Risco × retorno em ${windowLabel(risk.window)}`;
  return sentence.charAt(0).toUpperCase() + sentence.slice(1);
}

/**
 * A resposta da tela, no resumo do cabeçalho: a oscilação contra o Ibovespa e
 * a maior queda ("Em 12 meses, a carteira oscilou 8,4% ao ano, menos da
 * metade do Ibovespa (17,9%); a maior queda foi de 6,85%, já recuperada.").
 * Sem a volatilidade da carteira, nada: a faixa diz o que falta.
 */
export function riskAnswer(risk: Risk): string | null {
  const sentence = volatilitySentence(risk);
  if (sentence === null) return null;
  const drawdown = risk.portfolio?.drawdown;
  let fall = "";
  if (drawdown) {
    const depth = formatPercent(Math.abs(drawdown.depth_percent), 2);
    fall = `; a maior queda foi de ${depth}, ${drawdown.recovered ? "já recuperada" : "ainda não recuperada"}`;
  } else if (risk.portfolio?.return_percent != null) {
    fall = "; não houve queda na janela";
  }
  return `Em ${windowLabel(risk.window)}, ${sentence}${fall}.`;
}

/**
 * Os ativos pela parte do risco, da maior para a menor (a pergunta da tela é
 * risco, não peso); no empate, e para quem não entra na conta (no fim), pelo
 * peso.
 */
export function byRiskShare(assets: readonly AssetRisk[]): AssetRisk[] {
  const share = (a: AssetRisk) => a.risk_share_percent ?? Number.NEGATIVE_INFINITY;
  return [...assets].sort((a, b) => {
    if (share(a) !== share(b)) return share(b) > share(a) ? 1 : -1;
    return b.weight_percent - a.weight_percent;
  });
}

/** Os ativos pelo peso, do maior para o menor (a ordem da Carteira); no empate, pelo nome. */
export function byWeight(assets: readonly AssetRisk[]): AssetRisk[] {
  return [...assets].sort((a, b) => b.weight_percent - a.weight_percent || a.label.localeCompare(b.label, "pt-BR"));
}

/** Os `count` ativos com a maior parte do risco da carteira de hoje (só os que entram na conta). */
export function topShares(assets: readonly AssetRisk[], count: number): AssetRisk[] {
  return byRiskShare(assets)
    .filter((a) => a.risk_share_percent !== null)
    .slice(0, count);
}

/**
 * O título das maiores partes do risco: o ativo que mais pesa no risco e o
 * peso dele na carteira ("BTC responde por 11,1% do risco com 3,0% do peso").
 * Sem parte do risco calculada, só o que o painel é.
 */
export function sharesTitle(top: readonly AssetRisk[]): string {
  const [first] = top;
  if (first?.risk_share_percent == null) return "As maiores partes do risco";
  return `${first.label} responde por ${formatPercent(first.risk_share_percent, 1)} do risco com ${formatPercent(
    first.weight_percent,
    1,
  )} do peso`;
}

/**
 * Os `count` pares com a maior correlação da matriz, fora a diagonal, do maior
 * para o menor (no empate, na ordem da matriz). Par sem número (poucos pregões
 * em comum) não entra. É a mesma conta dos pares do servidor, com mais pares:
 * o painel ao lado do gráfico tem lugar para eles.
 */
export function strongestPairs(
  ids: readonly string[],
  values: ReadonlyArray<ReadonlyArray<number | null>>,
  count: number,
): Array<{ a: string; b: string; value: number }> {
  const pairs: Array<{ a: string; b: string; value: number }> = [];
  for (let i = 0; i < ids.length; i += 1) {
    for (let j = i + 1; j < ids.length; j += 1) {
      const value = values[i]?.[j];
      const a = ids[i];
      const b = ids[j];
      if (value != null && a !== undefined && b !== undefined) pairs.push({ a, b, value });
    }
  }
  // `sort` é estável: no empate, fica a ordem da matriz.
  return pairs.sort((x, y) => y.value - x.value).slice(0, count);
}

/**
 * O título dos pares: o par que mais anda junto e o número dele ("BTC e ETH
 * são o par que mais anda junto (0,81)"). Abaixo de 0,2 a correlação é "quase
 * sem relação" (riskFormat), e o título diz isso em vez de chamar de par.
 */
export function pairsTitle(pair: { a: string; b: string; value: number } | null): string {
  if (!pair) return "Os pares que mais andam juntos";
  if (pair.value < 0.2) return `Nenhum par anda junto: o maior valor é ${formatCoefficient(pair.value)}`;
  return `${pair.a} e ${pair.b} são o par que mais anda junto (${formatCoefficient(pair.value)})`;
}

/* ---------------- Queda desde o pico ---------------- */

/** Abaixo disto a queda arredonda para 0,00%: é o pico. */
const AT_PEAK = -0.005;

/** O último elemento que cumpre a condição (e a posição dele); o `findLast` é do ES2023. */
function lastWhere<T>(items: readonly T[], test: (item: T) => boolean): { item: T; index: number } | null {
  for (let index = items.length - 1; index >= 0; index -= 1) {
    const item = items[index] as T;
    if (test(item)) return { item, index };
  }
  return null;
}

/** O último valor que a lista tem (a linha pode terminar antes do fim); `null` sem nenhum. */
export function lastNumber(values: ReadonlyArray<number | null>): number | null {
  return lastWhere(values, (v) => v !== null)?.item ?? null;
}

/** Onde a carteira está na curva da queda: a queda de hoje e o pico de onde ela conta. */
export type DrawdownNow = { value: number; date: string; peak: string; atPeak: boolean };

/** O último ponto da carteira na curva da queda e a data do pico mais recente. `null` sem a carteira. */
export function drawdownNow(points: readonly CurvePoint[]): DrawdownNow | null {
  const last = lastWhere(points, (p) => p.portfolio !== null);
  const value = last?.item.portfolio;
  if (!last || value == null) return null;
  const peak = lastWhere(points.slice(0, last.index + 1), (p) => p.portfolio !== null && p.portfolio > AT_PEAK);
  return { value, date: last.item.date, peak: peak?.item.date ?? last.item.date, atPeak: value > AT_PEAK };
}

/**
 * O título da queda desde o pico: onde a carteira está hoje em relação ao
 * maior valor da janela ("A carteira está 2,10% abaixo do pico de
 * 12/10/2026"; "A carteira está no pico, renovado em 26/11/2026"). Sem a
 * carteira na curva, só o que o gráfico é.
 */
export function drawdownTitle(points: readonly CurvePoint[], window: RiskWindow): string {
  const now = drawdownNow(points);
  if (!now) return `Queda desde o pico em ${windowLabel(window)}`;
  if (now.atPeak) return `A carteira está no pico, renovado em ${isoDay(now.date, true)}`;
  return `A carteira está ${formatPercent(Math.abs(now.value), 2)} abaixo do pico de ${isoDay(now.peak, true)}`;
}

/** Quantos pregões da curva há do dia `from` ao dia `to`; `null` se alguma das datas não está nela. */
export function sessionsBetween(points: readonly CurvePoint[], from: string, to: string): number | null {
  const start = points.findIndex((p) => p.date === from);
  const end = points.findIndex((p) => p.date === to);
  return start < 0 || end < 0 ? null : end - start;
}

/** "levou 48 pregões para voltar" ou "ainda não voltou". */
function recovery(points: readonly CurvePoint[], drawdown: Drawdown): string {
  if (!drawdown.recovered) return "ainda não voltou";
  const sessions = sessionsBetween(points, drawdown.peak, drawdown.recovered);
  if (sessions === null) return "já voltou";
  return `levou ${sessions} ${plural(sessions, ["pregão", "pregões"])} para voltar`;
}

/**
 * A frase do subtítulo com a referência: a maior queda da janela, quanto
 * demorou para voltar ao pico (do pico à volta) e a mesma conta do
 * Ibovespa ("A maior queda em 12 meses foi de 6,85% e levou 48 pregões para
 * voltar; a do Ibovespa, 12,40%, ainda não voltou."). Sem queda da carteira,
 * diz isso.
 */
export function drawdownSummary(risk: Risk): string {
  const label = windowLabel(risk.window);
  const points = risk.drawdown_series;
  const own = risk.portfolio?.drawdown;
  const index = risk.benchmark?.drawdown;
  const indexName = risk.benchmark?.label ?? "Ibovespa";
  const indexPart = index ? `${formatPercent(Math.abs(index.depth_percent), 2)}, ${recovery(points, index)}` : null;
  if (own) {
    const head = `A maior queda em ${label} foi de ${formatPercent(Math.abs(own.depth_percent), 2)} e ${recovery(points, own)}`;
    return indexPart ? `${head}; a do ${indexName}, ${indexPart}.` : `${head}.`;
  }
  if (risk.portfolio?.return_percent != null) {
    const head = `A carteira não teve queda em ${label}`;
    return indexPart ? `${head}; a maior queda do ${indexName} foi de ${indexPart}.` : `${head}.`;
  }
  return indexPart ? `A maior queda do ${indexName} em ${label} foi de ${indexPart}.` : "";
}

/* ---------------- Volatilidade móvel ---------------- */

/** Quantos pregões de volta "há 6 meses" vale na linha móvel (uns 126). */
const SIX_MONTHS = 126;
/** Quanto a oscilação precisa mudar, em pontos percentuais, para a frase dizer que subiu ou caiu. */
const MOVED = 1;

type ValuePoint = { date: string; value: number };

/** Os pontos da carteira, ou do Ibovespa, numa curva. */
export function sideOf(points: readonly CurvePoint[], side: "portfolio" | "benchmark"): ValuePoint[] {
  return points.flatMap((p) => {
    const value = p[side];
    return value === null ? [] : [{ date: p.date, value }];
  });
}

/**
 * O título da volatilidade móvel: a oscilação de hoje contra a de 6 meses
 * atrás ("A oscilação da carteira caiu de 11,2% para 8,0% ao ano em 6 meses"),
 * ou só a de hoje quando a linha não tem 6 meses. Mudança menor que 1 ponto
 * percentual é "como há 6 meses". Sem a carteira, só o que o gráfico é.
 */
export function volatilityTitle(points: readonly CurvePoint[], days: number): string {
  const own = sideOf(points, "portfolio");
  const last = own.at(-1);
  if (!last) return `Volatilidade dos últimos ${days} pregões`;
  const now = formatVolatility(last.value);
  const before = own.length > SIX_MONTHS ? own[own.length - 1 - SIX_MONTHS] : undefined;
  if (!before) return `A oscilação da carteira está em ${now}`;
  const was = formatPercent(before.value, 1);
  const change = last.value - before.value;
  if (Math.abs(change) < MOVED) return `A oscilação da carteira está em ${now}, como há 6 meses (${was})`;
  return `A oscilação da carteira ${change < 0 ? "caiu" : "subiu"} de ${was} para ${now} em 6 meses`;
}

/**
 * O subtítulo: o que o gráfico mede e, no último pregão em que as duas
 * linhas existem, a razão contra o Ibovespa, com as mesmas palavras da
 * resposta do topo.
 */
export function volatilitySubtitle(points: readonly CurvePoint[], days: number, indexName = "Ibovespa"): string {
  const measure = `Volatilidade dos últimos ${days} pregões, levada para o ano, em %`;
  const both = lastWhere(points, (p) => p.portfolio !== null && p.benchmark !== null)?.item;
  if (!both || both.portfolio === null || both.benchmark === null) return measure;
  const relation = volatilityRelation(both.portfolio, both.benchmark);
  return relation
    ? `${measure}; hoje a carteira oscila ${relation} ${indexName} (${formatPercent(both.benchmark, 1)})`
    : measure;
}

/* ---------------- Diversificação do risco ---------------- */

/** A correlação a partir da qual o par é "junto" ou "oposto" (abaixo disso, quase sem relação). */
const RELATED = 0.2;

/**
 * O título da correlação média: a da janela escolhida e a de outra para
 * comparar (a de 5 anos; a de 12 meses quando a escolhida é a de 5 anos).
 * "Em média, os pares andam juntos 0,34 em 12 meses; em 5 anos, 0,28".
 */
export function averageTitle(windows: readonly DiversificationWindow[], selected: RiskWindow): string {
  const own = windows.find((w) => w.window === selected)?.average;
  if (own == null) return "A correlação média dos pares, por janela";
  const label = windowLabel(selected);
  const number = formatCoefficient(own);
  let head: string;
  if (own >= RELATED) head = `Em média, os pares andam juntos ${number} em ${label}`;
  else if (own <= -RELATED) head = `Em média, os pares andam em sentido oposto ${number} em ${label}`;
  else head = `Em média, os pares quase não andam juntos em ${label} (${number})`;
  const other: RiskWindow = selected === "60m" ? "12m" : "60m";
  const reference = windows.find((w) => w.window === other)?.average;
  return reference == null ? head : `${head}; em ${windowLabel(other)}, ${formatCoefficient(reference)}`;
}

/**
 * O título dos pares que menos andam juntos: o de menor correlação da janela
 * ("IVVB11 e Tesouro Selic 2029 são o par que mais anda em sentido oposto
 * (−0,21)"). Acima de −0,2 a correlação é "quase sem relação" (como no painel
 * dos pares que andam juntos): o título diz que nenhum par anda em sentido
 * oposto e o menor valor.
 */
export function oppositeTitle(window: DiversificationWindow | undefined): string {
  const first = window?.lowest_pairs[0];
  if (!first) return "Os pares que mais andam em sentido oposto";
  if (first.value > -RELATED) return `Nenhum par anda em sentido oposto: o menor valor é ${formatCoefficient(first.value)}`;
  return `${first.a_label} e ${first.b_label} são o par que mais anda em sentido oposto (${formatCoefficient(first.value)})`;
}
