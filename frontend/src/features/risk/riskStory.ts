import type {
  AssetRisk,
  CurvePoint,
  DiversificationWindow,
  Drawdown,
  Risk,
  RiskWindow,
} from "../../api/riskTypes";
import { isoDay } from "../../lib/dates";
import { formatPercent, formatQuantity, formatSignedPercent, plural } from "../../lib/format";
import type { Money } from "../../lib/money";
import { describeCoefficient, formatCoefficient, formatVolatility, windowLabel } from "./riskFormat";

/*
 * Os títulos-conclusão do Risco (docs/design.md, "Gráficos e números") e o
 * "O seu número" de cada análise (docs/design.md, "Como ler"). Cada um é uma
 * regra pura sobre o dado da tela: fato com número e comparação, nunca
 * conselho (o risco é retrato do passado, não diz o que fazer com o dinheiro).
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

/** Um ativo que o risco × retorno desenha, com os dois números dele. */
export type PlottedAsset = AssetRisk & { volatility: number; return: number };

/** Os ativos que o risco × retorno desenha: com preço bastante para ter volatilidade e retorno na janela. */
export function plottedAssets(assets: readonly AssetRisk[]): PlottedAsset[] {
  return assets.flatMap((asset) => {
    const volatility = asset.metrics?.volatility_percent;
    const ret = asset.metrics?.return_percent;
    return asset.status === "ok" && volatility != null && ret != null ? [{ ...asset, volatility, return: ret }] : [];
  });
}

/**
 * O título do risco × retorno, na página "de onde vem o risco": quantos
 * ativos oscilaram mais que a carteira inteira ("31 dos 34 ativos oscilaram
 * mais que a carteira inteira (8,4% ao ano)"). É contagem do que está no
 * desenho, sem juízo. Com um ativo só, ele e a carteira; sem a volatilidade da
 * carteira ou sem ativo no desenho, só o que o gráfico é.
 */
export function riskReturnTitle(risk: Risk): string {
  const own = risk.portfolio?.volatility_percent;
  const plotted = plottedAssets(risk.assets);
  const [only] = plotted;
  if (own == null || !only) return `Risco × retorno em ${windowLabel(risk.window)}`;
  if (plotted.length === 1) {
    return `${only.label} oscilou ${formatVolatility(only.volatility)}; a carteira inteira, ${formatPercent(own, 1)}`;
  }
  const whole = `a carteira inteira (${formatVolatility(own)})`;
  const above = plotted.filter((asset) => asset.volatility > own).length;
  const total = plotted.length;
  if (above === total) return `Os ${total} ativos oscilaram mais que ${whole}`;
  if (above === 0) return `Nenhum dos ${total} ativos oscilou mais que ${whole}`;
  return `${above} dos ${total} ativos ${plural(above, ["oscilou", "oscilaram"])} mais que ${whole}`;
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
  return pairs.toSorted((x, y) => y.value - x.value).slice(0, count);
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
 * O título da volatilidade móvel: a de hoje contra a de 6 meses atrás ("A
 * volatilidade da carteira caiu de 11,2% para 8,0% ao ano em 6 meses"),
 * ou só a de hoje quando a linha não tem 6 meses. Mudança menor que 1 ponto
 * percentual é "como há 6 meses". Sem a carteira, só o que o gráfico é.
 */
export function volatilityTitle(points: readonly CurvePoint[], days: number): string {
  const own = sideOf(points, "portfolio");
  const last = own.at(-1);
  if (!last) return `Volatilidade dos últimos ${days} pregões`;
  const now = formatVolatility(last.value);
  const before = own.length > SIX_MONTHS ? own[own.length - 1 - SIX_MONTHS] : undefined;
  if (!before) return `A volatilidade da carteira está em ${now}`;
  const was = formatPercent(before.value, 1);
  const change = last.value - before.value;
  if (Math.abs(change) < MOVED) return `A volatilidade da carteira está em ${now}, como há 6 meses (${was})`;
  return `A volatilidade da carteira ${change < 0 ? "caiu" : "subiu"} de ${was} para ${now} em 6 meses`;
}

/**
 * O subtítulo: o que o gráfico mede e, no último pregão em que as duas
 * linhas existem, a razão contra o Ibovespa, com as mesmas palavras da
 * resposta do topo.
 */
export function volatilitySubtitle(points: readonly CurvePoint[], days: number, indexName = "Ibovespa"): string {
  const measure = `Volatilidade dos últimos ${days} pregões, levada para o ano, em %`;
  const both = lastWhere(points, (p) => p.portfolio !== null && p.benchmark !== null)?.item;
  if (both?.portfolio == null || both.benchmark === null) return measure;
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

/* ---------------- Como ler: o que o número da pessoa quer dizer ---------------- */

/*
 * "O seu número" de cada painel (docs/design.md, "Como ler"): o número da
 * pessoa em linguagem comum, com um exemplo tirado do próprio dado. Nunca
 * conselho, e nenhuma faixa que não seja a da própria medida (a correlação vai
 * de −1 a 1; as palavras "fortemente", "moderadamente" e "fracamente" são as
 * de `describeCoefficient`). O exemplo em reais é sempre sobre R$ 100, nunca
 * sobre o patrimônio; ainda assim passa por `useMoney()`: com o olho fechado a
 * frase sai em percentual, sem R$ nenhum.
 */

/** O valor de exemplo das frases: "cada R$ 100". */
const SAMPLE = 100;

/**
 * Quanto a volatilidade ao ano dá num pregão, em % (o desvio-padrão diário):
 * a anual é a diária × √(pregões por ano), então a volta é dividir.
 */
export function dailySwing(annualPercent: number, tradingDaysPerYear: number): number {
  return tradingDaysPerYear > 0 ? annualPercent / Math.sqrt(tradingDaysPerYear) : 0;
}

/** "cerca de R$ 0,53" (de cada R$ 100) ou, com o olho fechado, "cerca de 0,53%". */
function swingText(percent: number, money: Money): string {
  return `cerca de ${money.hidden ? formatPercent(percent, 2) : money.brl((SAMPLE * percent) / 100)}`;
}

/** Quem sobe e desce na frase: "cada R$ 100,00 da carteira"; com o olho fechado, "a carteira". */
function sampleOfPortfolio(money: Money): string {
  return money.hidden ? "a carteira" : `cada ${money.brl(SAMPLE)} da carteira`;
}

/**
 * A volatilidade da carteira num dia comum: "Num pregão comum de 12 meses,
 * cada R$ 100,00 da carteira subiu ou caiu cerca de R$ 0,53; no Ibovespa,
 * cerca de R$ 1,13." Sem a volatilidade da carteira, `null`; sem o Ibovespa,
 * só a carteira.
 */
export function volatilityReading(risk: Risk, money: Money): string | null {
  const own = risk.portfolio?.volatility_percent;
  if (own == null) return null;
  const perYear = risk.limits.trading_days_per_year;
  const head = `Num pregão comum de ${windowLabel(risk.window)}, ${sampleOfPortfolio(money)} subiu ou caiu ${swingText(
    dailySwing(own, perYear),
    money,
  )}`;
  const index = risk.benchmark;
  const indexVol = index?.volatility_percent;
  if (!index || indexVol == null) return `${head}.`;
  return `${head}; ${money.hidden ? "o" : "no"} ${index.label}, ${swingText(dailySwing(indexVol, perYear), money)}.`;
}

/** Quanto sobra de R$ 100 no fundo da queda: "R$ 93,15"; com o olho fechado, "6,85% menos". */
function leftAtTrough(depthPercent: number, money: Money): string {
  return money.hidden ? `${formatPercent(Math.abs(depthPercent), 2)} menos` : money.brl(SAMPLE + depthPercent);
}

/**
 * A maior queda em dinheiro de exemplo: "No pior momento de 12 meses, cada
 * R$ 100,00 que a carteira valia no pico valia R$ 93,15 (no Ibovespa,
 * R$ 87,60); o valor voltou ao pico em 21/05/2026." ("ainda não voltou ao
 * pico"). Série que só subiu diz isso; sem a carteira, `null`.
 */
export function drawdownReading(risk: Risk, money: Money): string | null {
  const own = risk.portfolio;
  if (!own) return null;
  const label = windowLabel(risk.window);
  if (!own.drawdown) {
    return own.return_percent == null
      ? null
      : `Em ${label}, a carteira não fechou nenhum pregão abaixo do maior valor que já tinha tido.`;
  }
  const left = leftAtTrough(own.drawdown.depth_percent, money);
  const worth = money.hidden
    ? `a carteira valia ${left} que no pico`
    : `cada ${money.brl(SAMPLE)} que a carteira valia no pico valia ${left}`;
  const index = risk.benchmark;
  const versus = index?.drawdown
    ? ` (${money.hidden ? "o" : "no"} ${index.label}, ${leftAtTrough(index.drawdown.depth_percent, money)})`
    : "";
  const back = own.drawdown.recovered
    ? `o valor voltou ao pico em ${isoDay(own.drawdown.recovered, true)}`
    : "ainda não voltou ao pico";
  return `No pior momento de ${label}, ${worth}${versus}; ${back}.`;
}

/**
 * A ponta da volatilidade móvel num dia comum, contra a de 6 meses atrás:
 * "Nos últimos 63 pregões, cada R$ 100,00 da carteira subiu ou caiu cerca de
 * R$ 0,50 num pregão comum; há 6 meses, cerca de R$ 0,71." Linha com menos de
 * 6 meses, só a de hoje; sem a carteira na linha, `null`.
 */
export function rollingReading(
  points: readonly CurvePoint[],
  days: number,
  tradingDaysPerYear: number,
  money: Money,
): string | null {
  const own = sideOf(points, "portfolio");
  const last = own.at(-1);
  if (!last) return null;
  const head = `Nos últimos ${days} pregões, ${sampleOfPortfolio(money)} subiu ou caiu ${swingText(
    dailySwing(last.value, tradingDaysPerYear),
    money,
  )} num pregão comum`;
  const before = own.length > SIX_MONTHS ? own[own.length - 1 - SIX_MONTHS] : undefined;
  return before ? `${head}; há 6 meses, ${swingText(dailySwing(before.value, tradingDaysPerYear), money)}.` : `${head}.`;
}

/** A partir de quanto a correlação é "forte" e "moderada" (as palavras de `describeCoefficient`). */
const STRONG = 0.7;
const MODERATE = 0.4;
/** Abaixo disto, duas médias de correlação são "a mesma" (o número tem duas casas). */
const SAME_AVERAGE = 0.05;

/** Como os ativos andam, pela média: as faixas são as da própria medida (−1 a 1). */
function togetherWords(average: number): { phrase: string; meaning: string } {
  if (average <= -RELATED) {
    return { phrase: "tendem a andar em sentidos opostos", meaning: "num pregão em que uns sobem, outros tendem a cair" };
  }
  if (average < RELATED) {
    return { phrase: "quase não andam juntos", meaning: "o sobe e desce de um diz pouco sobre o dos outros" };
  }
  if (average < STRONG) {
    return {
      phrase: "andam em parte juntos",
      meaning: "num pregão em que um sobe ou cai, os outros tendem a ir para o mesmo lado, mas nem sempre",
    };
  }
  return {
    phrase: "quase sempre andam juntos",
    meaning: "num pregão em que um sobe ou cai, quase todos vão para o mesmo lado",
  };
}

/** Um par da matriz, pelos `id` dos dois ativos. */
export type Pair = { a: string; b: string; value: number };

/** Um par de ativos pelo nome que a tela mostra, com a correlação dele. */
export type NamedPair = { a: string; b: string; value: number };

/** O par com o nome que a tela mostra ("?" para o ativo que a lista não tem); `null` sem par. */
export function namedPair(assets: readonly AssetRisk[], pair: Pair | undefined): NamedPair | null {
  if (!pair) return null;
  const byId = new Map(assets.map((asset) => [asset.asset_id, asset.label]));
  return { a: byId.get(pair.a) ?? "?", b: byId.get(pair.b) ?? "?", value: pair.value };
}

/**
 * A resposta da página "o que anda junto", no resumo do cabeçalho: "Em 12
 * meses, os ativos andam em parte juntos: a correlação média dos pares é 0,30,
 * numa escala de −1 a 1; o par que mais anda junto é BTC e ETH (0,81)." Sem a
 * média, só o par (quando anda junto de fato); sem nenhum dos dois, `null`.
 */
export function togetherAnswer(average: number | null, pair: NamedPair | null, window: RiskWindow): string | null {
  const label = windowLabel(window);
  const strongest =
    pair && pair.value >= RELATED
      ? `o par que mais anda junto é ${pair.a} e ${pair.b} (${formatCoefficient(pair.value)})`
      : null;
  if (average === null) return strongest ? `Em ${label}, ${strongest}.` : null;
  const head = `Em ${label}, os ativos ${togetherWords(average).phrase}: a correlação média dos pares é ${formatCoefficient(
    average,
  )}, numa escala de −1 a 1`;
  return strongest ? `${head}; ${strongest}.` : `${head}.`;
}

/**
 * A correlação média em palavras, e contra a outra janela (a de 5 anos; a de
 * 12 meses quando a escolhida é a de 5 anos): "Em média, os ativos andam em
 * parte juntos: num pregão em que um sobe ou cai, os outros tendem a ir para o
 * mesmo lado, mas nem sempre. Em 12 meses andam mais juntos do que em 5 anos
 * (0,30 contra 0,24)." Sem a média da janela, `null`.
 */
export function averageReading(windows: readonly DiversificationWindow[], selected: RiskWindow): string | null {
  const own = windows.find((w) => w.window === selected)?.average;
  if (own == null) return null;
  const { phrase, meaning } = togetherWords(own);
  const head = `Em média, os ativos ${phrase}: ${meaning}.`;
  const other: RiskWindow = selected === "60m" ? "12m" : "60m";
  const reference = windows.find((w) => w.window === other)?.average;
  if (reference == null) return head;
  const span = `Em ${windowLabel(selected)} andam`;
  const versus = windowLabel(other);
  if (Math.abs(own - reference) < SAME_AVERAGE) {
    return `${head} ${span} tão juntos quanto em ${versus} (${formatCoefficient(own)} e ${formatCoefficient(reference)}).`;
  }
  return `${head} ${span} ${own > reference ? "mais" : "menos"} juntos do que em ${versus} (${formatCoefficient(
    own,
  )} contra ${formatCoefficient(reference)}).`;
}

/**
 * O par que mais anda junto, em palavras: "BTC e ETH vão para o mesmo lado na
 * grande maioria dos pregões (0,81): no sobe e desce, contam quase como um
 * ativo só." Abaixo de 0,2 nenhum par anda junto de forma clara, e a frase
 * diz isso. Sem par, `null`.
 */
export function pairReading(pair: NamedPair | null): string | null {
  if (!pair) return null;
  const names = `${pair.a} e ${pair.b}`;
  const value = formatCoefficient(pair.value);
  if (pair.value < RELATED) {
    return `Nenhum par anda junto de forma clara: mesmo o maior valor, ${value} (${names}), fica perto de zero, que é andar sem relação.`;
  }
  if (pair.value < MODERATE) {
    return `${names} são o par que mais anda junto, e mesmo assim a relação é fraca (${value}): cada um tem bastante movimento próprio.`;
  }
  if (pair.value < STRONG) {
    return `${names} vão para o mesmo lado na maior parte dos pregões (${value}), mas cada um ainda tem movimento próprio.`;
  }
  return `${names} vão para o mesmo lado na grande maioria dos pregões (${value}): no sobe e desce, contam quase como um ativo só.`;
}

/**
 * O par que mais anda em sentido oposto, em palavras: "MSFT e Tesouro
 * Prefixado 2031 tendem a ir para lados opostos, mas a relação é fraca
 * (−0,20): acontece só em parte dos pregões." Acima de −0,2 nenhum par anda
 * em sentido oposto de forma clara. Sem par, `null`.
 */
export function oppositeReading(window: DiversificationWindow | undefined): string | null {
  const first = window?.lowest_pairs[0];
  if (!first) return null;
  const names = `${first.a_label} e ${first.b_label}`;
  const value = formatCoefficient(first.value);
  if (first.value > -RELATED) {
    return `Nenhum par anda em sentido oposto de forma clara: o menor valor, ${value} (${names}), fica perto de zero, que é andar sem relação.`;
  }
  if (first.value > -MODERATE) {
    return `${names} tendem a ir para lados opostos, mas a relação é fraca (${value}): acontece só em parte dos pregões.`;
  }
  if (first.value > -STRONG) {
    return `${names} vão para lados opostos na maior parte dos pregões (${value}): quando um sobe, o outro costuma cair.`;
  }
  return `${names} vão para lados opostos na grande maioria dos pregões (${value}): quando um sobe, o outro cai.`;
}

/** Os pares da matriz por faixa da própria medida. */
export type CorrelationBands = {
  /** Pares com número, fora da diagonal. */
  pairs: number;
  /** Andam juntos: 0,2 ou mais. */
  together: number;
  /** Entre os que andam juntos, os de 0,7 ou mais. */
  strong: number;
  /** Andam em sentido oposto: −0,2 ou menos. */
  opposite: number;
  /** Entre −0,2 e 0,2: sem relação clara. */
  unrelated: number;
  /** O valor do par, quando a matriz só tem um. */
  only: number | null;
};

/** Conta os pares da matriz em cada faixa (cada par uma vez; par sem número fica de fora). */
export function correlationBands(values: ReadonlyArray<ReadonlyArray<number | null>>): CorrelationBands {
  const all: number[] = [];
  for (let i = 0; i < values.length; i += 1) {
    for (let j = i + 1; j < values.length; j += 1) {
      const value = values[i]?.[j];
      if (value != null) all.push(value);
    }
  }
  const together = all.filter((v) => v >= RELATED).length;
  const opposite = all.filter((v) => v <= -RELATED).length;
  return {
    pairs: all.length,
    together,
    strong: all.filter((v) => v >= STRONG).length,
    opposite,
    unrelated: all.length - together - opposite,
    only: all.length === 1 ? (all[0] ?? null) : null,
  };
}

/** "412 andam juntos", "1 anda junto", "nenhum anda junto". */
function countOf(count: number, [one, many, none]: [string, string, string]): string {
  if (count === 0) return none;
  return `${count} ${plural(count, [one, many])}`;
}

/**
 * A matriz inteira em uma frase, pela contagem dos pares em cada faixa: "Dos
 * 561 pares, 412 andam juntos (0,2 ou mais), 31 deles fortemente (0,7 ou
 * mais); 147 não têm relação clara e 2 andam em sentido oposto (−0,2 ou
 * menos)." Com um par só, o número dele em palavras; sem par, `null`.
 */
export function matrixReading(values: ReadonlyArray<ReadonlyArray<number | null>>): string | null {
  const bands = correlationBands(values);
  if (bands.pairs === 0) return null;
  if (bands.only !== null) {
    return `O único par da matriz tem correlação de ${formatCoefficient(bands.only)}: ${describeCoefficient(bands.only)}.`;
  }
  const together = countOf(bands.together, ["anda junto", "andam juntos", "nenhum anda junto"]);
  const strong = bands.together === 0 ? "" : `, ${bands.strong === 0 ? "nenhum" : bands.strong} deles fortemente (0,7 ou mais)`;
  const unrelated = countOf(bands.unrelated, ["não tem relação clara", "não têm relação clara", "todos têm relação clara"]);
  const opposite = countOf(bands.opposite, ["anda em sentido oposto", "andam em sentido oposto", "nenhum anda em sentido oposto"]);
  return `Dos ${bands.pairs} pares, ${together} (0,2 ou mais)${strong}; ${unrelated} e ${opposite} (−0,2 ou menos).`;
}

/** Abaixo disto, em pontos percentuais, a parte do risco e o peso somados são "o mesmo". */
const SAME_SHARE = 0.5;

/**
 * As maiores partes do risco somadas contra o peso delas: "Os 5 ativos de
 * maior parte respondem juntos por 29,1% do risco com 17,8% do peso: pesam
 * mais na oscilação da carteira do que no valor dela." Com um ativo só na
 * conta, diz isso; sem parte do risco calculada, `null`.
 */
export function sharesReading(top: readonly AssetRisk[]): string | null {
  const counted = top.filter((asset) => asset.risk_share_percent !== null);
  const [first] = counted;
  if (!first) return null;
  if (counted.length === 1) {
    return `${first.label} é o único ativo na conta: a oscilação medida da carteira de hoje vem toda dele.`;
  }
  const share = counted.reduce((sum, asset) => sum + (asset.risk_share_percent ?? 0), 0);
  const weight = counted.reduce((sum, asset) => sum + asset.weight_percent, 0);
  let compare = "pesam na oscilação da carteira o mesmo que no valor dela";
  if (share - weight > SAME_SHARE) compare = "pesam mais na oscilação da carteira do que no valor dela";
  else if (weight - share > SAME_SHARE) compare = "pesam menos na oscilação da carteira do que no valor dela";
  return `Os ${counted.length} ativos de maior parte respondem juntos por ${formatPercent(share, 1)} do risco com ${formatPercent(
    weight,
    1,
  )} do peso: ${compare}.`;
}

/**
 * A resposta da página "de onde vem o risco", no resumo do cabeçalho: "Com os
 * pesos de hoje, a carteira teria oscilado 9,8% ao ano em 12 meses; BTC é
 * quem mais pesa nisso: 11,1% do risco com 3,0% do peso." Sem a conta da
 * carteira de hoje, só o ativo; sem parte do risco calculada, `null`.
 */
export function sourcesAnswer(risk: Risk, top: readonly AssetRisk[]): string | null {
  const [first] = top;
  if (first?.risk_share_percent == null) return null;
  const share = `${formatPercent(first.risk_share_percent, 1)} do risco com ${formatPercent(first.weight_percent, 1)} do peso`;
  const label = windowLabel(risk.window);
  if (!risk.model) return `Em ${label}, ${first.label} é quem mais pesa no risco: ${share}.`;
  return `Com os pesos de hoje, a carteira teria oscilado ${formatVolatility(
    risk.model.volatility_percent,
  )} em ${label}; ${first.label} é quem mais pesa nisso: ${share}.`;
}

/**
 * As duas pontas do risco × retorno, para ensinar a ler os eixos com o
 * próprio dado: "Mais à direita está BTC, quem mais oscilou (81,0% ao ano),
 * com retorno de +10,00%; mais à esquerda, Tesouro Prefixado 2031 (7,1% ao
 * ano), com +28,00%." Com um ativo só, os dois números dele; sem ativo no
 * desenho, `null`.
 */
export function riskReturnReading(risk: Risk): string | null {
  const plotted = plottedAssets(risk.assets);
  const [first] = plotted;
  if (!first) return null;
  if (plotted.length === 1) {
    return `${first.label} oscilou ${formatVolatility(first.volatility)} e teve retorno de ${formatSignedPercent(
      first.return,
      2,
    )} em ${windowLabel(risk.window)}.`;
  }
  const most = plotted.reduce((a, b) => (b.volatility > a.volatility ? b : a), first);
  const least = plotted.reduce((a, b) => (b.volatility < a.volatility ? b : a), first);
  return `Mais à direita está ${most.label}, quem mais oscilou (${formatVolatility(most.volatility)}), com retorno de ${formatSignedPercent(
    most.return,
    2,
  )}; mais à esquerda, ${least.label} (${formatVolatility(least.volatility)}), com ${formatSignedPercent(least.return, 2)}.`;
}

/**
 * Quantos ativos a tabela consegue medir: "Dos 36 ativos, 34 têm preço
 * bastante para medir na janela e 31 entram na conta da parte do risco; os
 * outros dizem o motivo na própria linha." Sem ativo, `null`.
 */
export function assetsReading(assets: readonly AssetRisk[]): string | null {
  const total = assets.length;
  if (total === 0) return null;
  const measured = assets.filter((asset) => asset.status === "ok").length;
  const counted = assets.filter((asset) => asset.risk_share_percent !== null).length;
  if (total === 1) {
    return measured === 1
      ? "O único ativo tem preço bastante para medir na janela."
      : "O único ativo não tem número na janela: a linha dele diz o motivo.";
  }
  if (measured === total && counted === total) {
    return `Os ${total} ativos têm preço bastante para medir na janela e entram na conta da parte do risco.`;
  }
  return `Dos ${total} ativos, ${measured} ${plural(measured, ["tem", "têm"])} preço bastante para medir na janela e ${counted} ${plural(
    counted,
    ["entra", "entram"],
  )} na conta da parte do risco; os outros dizem o motivo na própria linha.`;
}
