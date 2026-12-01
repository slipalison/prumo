import type {
  BenchmarkCode,
  ClassesPerformance,
  NetWorthBridge,
  Performance,
  PerformancePeriod,
} from "../../api/performanceTypes";
import { CLASS_META } from "../../lib/assetClasses";
import { isoDay, isoMonthLabel } from "../../lib/dates";
import { formatPercent, formatPoints, formatSignedPercent, plural } from "../../lib/format";
import type { Money } from "../../lib/money";
import { direction, excessOver, percentOf, relationWord } from "../../lib/story";
import type { BridgeMonth } from "./bridgeMonths";
import { ROLLING_MIN_WINDOWS, type RollingWindow } from "./rollingCdi";

/*
 * Os títulos-conclusão do Desempenho (docs/design.md, "Gráficos e números").
 * Cada um é uma regra pura sobre o dado da tela: fato com número, comparação
 * e período, nunca conselho.
 */

/** `2026-11-25` menos `months` meses, no mesmo dia (preso ao fim do mês: 31/03 − 1 mês = 28/02 ou 29/02). */
function monthsBefore(iso: string, months: number): string {
  const [year, month, day] = iso.split("-").map(Number);
  if (!year || !month || !day) return iso;
  const total = year * 12 + (month - 1) - months;
  const y = Math.floor(total / 12);
  const m = (total % 12) + 1;
  const last = new Date(Date.UTC(y, m, 0)).getUTCDate();
  return `${y}-${String(m).padStart(2, "0")}-${String(Math.min(day, last)).padStart(2, "0")}`;
}

/** A base que o período pede, se a série fosse longa o bastante (docs/desempenho.md, "Períodos"). */
function expectedBase(period: PerformancePeriod, to: string): string | null {
  const [year, month] = to.split("-");
  switch (period) {
    case "month":
      return `${year}-${month}-01`;
    case "ytd":
      return `${year}-01-01`;
    case "12m":
      return monthsBefore(to, 12);
    case "2y":
      return monthsBefore(to, 24);
    case "5y":
      return monthsBefore(to, 60);
    case "all":
      return null;
  }
}

const PERIOD_PHRASE: Record<Exclude<PerformancePeriod, "all">, string> = {
  month: "no mês",
  ytd: "no ano",
  "12m": "em 12 meses",
  "2y": "em 2 anos",
  "5y": "em 5 anos",
};

/**
 * Como a frase diz o período: "em 12 meses", "no ano"… ou "desde 27/03/2026"
 * quando a série é mais nova que o período (a janela começa depois da base que
 * o período pediria) e em "Tudo".
 */
export function periodPhrase(period: PerformancePeriod, window: Performance["window"]): string {
  if (!window) return period === "all" ? "desde o início" : PERIOD_PHRASE[period];
  const expected = expectedBase(period, window.to);
  if (period === "all" || (expected !== null && window.from > expected)) return `desde ${isoDay(window.from, true)}`;
  return PERIOD_PHRASE[period];
}

/** O rótulo do primeiro número da faixa, pelo chip: "Em 12 meses", "No ano"… e "Desde o início" em "Tudo". */
export function periodLabel(period: PerformancePeriod): string {
  if (period === "all") return "Desde o início";
  return capitalize(PERIOD_PHRASE[period]);
}

function capitalize(text: string): string {
  return text.charAt(0).toUpperCase() + text.slice(1);
}

/** A rentabilidade do CDI no período da tela, se veio. */
export function cdiReturn(perf: Performance): number | null {
  return perf.benchmarks.find((b) => b.code === "cdi")?.return_percent ?? null;
}

/**
 * A resposta da tela, no resumo do cabeçalho, pela mesma regra do
 * `returnTitle`: "Em 12 meses, a carteira rendeu 96% do CDI: +13,95% contra
 * +14,60%." Sem dois fechamentos no período, nada (a tela diz de quando a
 * série começa).
 */
export function returnAnswer(perf: Performance, period: PerformancePeriod): string | null {
  const value = perf.return_percent;
  if (value === null || !perf.window || perf.window.from === perf.window.to) return null;
  const span = capitalize(periodPhrase(period, perf.window));
  const cdi = cdiReturn(perf);
  if (value < 0) {
    const fall = `${span}, a carteira caiu ${formatPercent(Math.abs(value), 2)}`;
    return cdi === null ? `${fall}.` : `${fall}; o CDI rendeu ${formatSignedPercent(cdi, 2)}.`;
  }
  const own = formatSignedPercent(value, 2);
  const ratio = percentOf(value, cdi);
  if (ratio !== null && cdi !== null) {
    return `${span}, a carteira rendeu ${formatPercent(ratio, 0)} do CDI: ${own} contra ${formatSignedPercent(cdi, 2)}.`;
  }
  if (cdi !== null) return `${span}, a carteira rendeu ${own}; o CDI, ${formatSignedPercent(cdi, 2)}.`;
  return `${span}, a carteira rendeu ${own}.`;
}

/**
 * O título do gráfico "Rentabilidade contra os índices": quanto a carteira
 * rendeu em percentual do CDI no período ("A carteira rendeu 96% do CDI em 12
 * meses"). Sem CDI que subiu, o fato sem a razão; carteira no negativo, a queda
 * com o CDI ao lado (percentual negativo do CDI engana).
 */
export function returnTitle(perf: Performance, period: PerformancePeriod): string {
  const span = periodPhrase(period, perf.window);
  const value = perf.return_percent;
  if (value === null) return `Rentabilidade da carteira ${span}`;
  const cdi = cdiReturn(perf);
  if (value < 0) {
    const fall = `A carteira caiu ${formatPercent(Math.abs(value), 2)} ${span}`;
    return cdi === null ? fall : `${fall}; o CDI rendeu ${formatSignedPercent(cdi, 2)}`;
  }
  const ratio = percentOf(value, cdi);
  if (ratio !== null) return `A carteira rendeu ${formatPercent(ratio, 0)} do CDI ${span}`;
  return `A carteira rendeu ${formatSignedPercent(value, 2)} ${span}`;
}

/** O que o gráfico mede, sob o título: "Rentabilidade acumulada, de 25/11/2025 a 25/11/2026" (o cartão de compartilhar usa esta forma). */
export function returnSubtitle(perf: Performance): string {
  if (!perf.window) return "Rentabilidade acumulada no período";
  return `Rentabilidade acumulada, de ${isoDay(perf.window.from, true)} a ${isoDay(perf.window.to, true)}`;
}

/**
 * O fim do subtítulo do gráfico de rentabilidade, depois do que ele mede e
 * contra o quê: ", de 25/11/2025 a 25/11/2026" (", no período" sem janela).
 */
export function returnRange(perf: Performance): string {
  if (!perf.window) return ", no período";
  return `, de ${isoDay(perf.window.from, true)} a ${isoDay(perf.window.to, true)}`;
}

/**
 * O título de "Patrimônio × aportado": o que o mercado fez com o dinheiro no
 * período ("O mercado somou R$ 8,6 mil aos R$ 18 mil aportados em 12 meses";
 * "tirou R$ X dos R$ Y aportados" na baixa). Sem base, "desde o começo". Com o
 * olho fechado, o valor e o sentido também são informação: o título diz só o
 * que o gráfico é.
 */
export function marketTitle(bridge: NetWorthBridge | null, period: PerformancePeriod, money: Money): string {
  const span = bridge?.from ? periodPhrase(period, { from: bridge.from, to: bridge.to }) : "desde o começo";
  if (!bridge || money.hidden) return `Patrimônio × aportado ${span}`;
  const market = direction(bridge.market);
  if (market === "flat") return `O mercado não mexeu no patrimônio ${span}`;
  const verb = market === "up" ? "somou" : "tirou";
  let flows = "";
  const contributions = direction(bridge.contributions);
  if (contributions === "up") {
    flows = ` ${market === "up" ? "aos" : "dos"} ${money.compact(bridge.contributions)} aportados`;
  } else if (contributions === "down") {
    flows = `, com ${money.compact(Math.abs(bridge.contributions))} retirados`;
  }
  return `O mercado ${verb} ${money.compact(Math.abs(bridge.market))}${flows} ${span}`;
}

/**
 * O nome do grupo de números da ponte, pelo período do chip: "Em 12 meses",
 * "No mês", "Desde 27/03/2026" (série mais nova que o período) e "Desde o
 * começo" quando a janela começa do zero.
 */
export function bridgeLabel(bridge: NetWorthBridge, period: PerformancePeriod): string {
  return capitalize(bridge.from ? periodPhrase(period, { from: bridge.from, to: bridge.to }) : "desde o começo");
}

/**
 * O título de "Por classe": entre as classes que têm índice (com dado no
 * período), quantas renderam acima dele, pela diferença composta ("2 de 3
 * classes renderam acima do índice delas em 12 meses"). Com uma só, ela e o
 * índice pelo nome; sem nenhuma, só o que o painel é.
 */
export function classesTitle(data: ClassesPerformance, period: PerformancePeriod): string {
  const span = periodPhrase(period, data.window);
  const compared = data.classes.flatMap((row) => {
    const excess = excessOver(row.return_percent, row.benchmark?.return_percent);
    return excess === null || !row.benchmark ? [] : [{ row, index: row.benchmark.label, dir: direction(excess) }];
  });
  const [only] = compared;
  if (!only) return `Rentabilidade por classe ${span}`;
  if (compared.length === 1) {
    const relation = only.dir === "flat" ? "igual ao" : `${relationWord(only.dir)} do`;
    return `${CLASS_META[only.row.asset_class].label} rendeu ${relation} ${only.index} ${span}`;
  }
  const total = compared.length;
  const above = compared.filter((c) => c.dir === "up").length;
  if (above === 0) return `Nenhuma das ${total} classes rendeu acima do índice dela ${span}`;
  if (above === total) return `As ${total} classes renderam acima do índice delas ${span}`;
  const one = above === 1;
  return `${above} de ${total} classes ${one ? "rendeu" : "renderam"} acima do índice ${one ? "dela" : "delas"} ${span}`;
}

/**
 * O título do ano a ano: em quantos meses a carteira ficou acima do índice de
 * "Comparar com" ("A carteira ficou acima do CDI em 11 de 25 meses"), contando
 * só os meses em que o índice tinha dado. Sem índice escolhido, só o que a
 * tabela é; sem mês com dado do índice, isso.
 */
export function monthsTitle(perf: Performance, compare: BenchmarkCode | null): string {
  const versus = perf.months_summary.versus.find((v) => v.code === compare);
  if (!versus) return "Ano a ano";
  if (versus.compared === 0) return `Ainda não há mês com o ${versus.label} para comparar`;
  return `A carteira ficou acima do ${versus.label} em ${versus.above} de ${versus.compared} ${
    versus.compared === 1 ? "mês" : "meses"
  }`;
}

/**
 * O título de "12 meses móveis": em quantas janelas de 12 meses (terminadas
 * no fim de cada mês) a carteira rendeu acima do CDI da mesma janela, pela
 * diferença composta ("Em 9 das últimas 12 janelas de 12 meses, a carteira
 * rendeu acima do CDI"). Empate não conta. Com menos de 12 janelas (24 meses
 * de série), uma janela boa pesaria demais: o título diz só o que o gráfico é.
 */
export function rollingTitle(windows: readonly RollingWindow[]): string {
  const total = windows.length;
  if (total < ROLLING_MIN_WINDOWS) return "Rentabilidade em 12 meses contra o CDI, mês a mês";
  const above = windows.filter((w) => direction(w.excess) === "up").length;
  if (above === total) return `Em todas as últimas ${total} janelas de 12 meses, a carteira rendeu acima do CDI`;
  if (above === 0) return `Em nenhuma das últimas ${total} janelas de 12 meses a carteira rendeu acima do CDI`;
  return `Em ${above} das últimas ${total} janelas de 12 meses, a carteira rendeu acima do CDI`;
}

/**
 * O fim do subtítulo dos 12 meses móveis, depois do que o gráfico mede: o
 * primeiro e o último fim de mês (", de dez/2025 a nov/2026"; ": nov/2026" com
 * uma janela só; nada sem janela).
 */
export function rollingRange(windows: readonly RollingWindow[]): string {
  const first = windows[0];
  const last = windows.at(-1);
  if (!first || !last) return "";
  if (first === last) return `: ${isoMonthLabel(last.end)}`;
  return `, de ${isoMonthLabel(first.end)} a ${isoMonthLabel(last.end)}`;
}

/**
 * "O seu número" dos 12 meses móveis (docs/design.md, "Como ler"): em quantos
 * períodos de 12 meses a carteira terminou acima do CDI e onde está o mais
 * recente ("Dos 13 períodos de 12 meses medidos, a carteira terminou acima do
 * CDI em 9; no mais recente (dez/2025 a nov/2026), ficou 0,57% abaixo do
 * CDI."). Com poucos períodos (menos de 12), só o mais recente, dizendo que
 * ainda são poucos; com menos de dois, `null` (o gráfico nem aparece).
 */
export function rollingReading(windows: readonly RollingWindow[]): string | null {
  const last = windows.at(-1);
  if (!last || windows.length < 2) return null;
  const span = `${isoMonthLabel(last.first)} a ${isoMonthLabel(last.end)}`;
  const side = direction(last.excess);
  const where =
    side === "flat" ? "empatou com o CDI" : `ficou ${formatPercent(Math.abs(last.excess), 2)} ${relationWord(side)} do CDI`;
  const total = windows.length;
  if (total < ROLLING_MIN_WINDOWS) {
    return `No período de 12 meses mais recente (${span}), a carteira ${where}. Ainda são ${total} períodos medidos: poucos para dizer se isso se repete.`;
  }
  const above = windows.filter((w) => direction(w.excess) === "up").length;
  const count = above === 0 ? "em nenhum" : `em ${above === total ? "todos" : above}`;
  return `Dos ${total} períodos de 12 meses medidos, a carteira terminou acima do CDI ${count}; no mais recente (${span}), ${where}.`;
}

/**
 * O título de "Mês a mês" do patrimônio: quanto o aporte e o mercado somaram
 * no período e em quantos meses o mercado passou do aporte ("Em 12 meses, o
 * aporte somou R$ 18 mil e o mercado somou R$ 8,6 mil; o mercado passou do
 * aporte em 4 de 13 meses"). Retirada e queda pelo nome ("as retiradas
 * somaram", "o mercado tirou"). Com o olho fechado, o valor e o sentido também
 * são informação: o título diz só o que o gráfico é.
 */
export function bridgeTitle(
  months: readonly BridgeMonth[],
  bridge: NetWorthBridge | null,
  period: PerformancePeriod,
  money: Money,
): string {
  const span = bridge?.from ? periodPhrase(period, { from: bridge.from, to: bridge.to }) : "desde o começo";
  if (money.hidden || months.length === 0) return `Aporte, mercado e proventos, mês a mês, ${span}`;
  const contributions = months.reduce((acc, m) => acc + m.contributions, 0);
  const market = months.reduce((acc, m) => acc + m.market, 0);
  const flows = direction(contributions);
  let put = "não houve aporte";
  if (flows === "up") put = `o aporte somou ${money.compact(contributions)}`;
  else if (flows === "down") put = `as retiradas passaram dos aportes em ${money.compact(Math.abs(contributions))}`;
  const moved = direction(market);
  let made = "o mercado ficou parado";
  if (moved === "up") made = `o mercado somou ${money.compact(market)}`;
  else if (moved === "down") made = `o mercado tirou ${money.compact(Math.abs(market))}`;
  const beat = months.filter((m) => direction(m.market - m.contributions) === "up").length;
  const monthWord = plural(months.length, ["mês", "meses"]);
  const count = beat === 0 ? "o mercado não passou do aporte em nenhum mês" : `o mercado passou do aporte em ${beat} de ${months.length} ${monthWord}`;
  return `${capitalize(span)}, ${put} e ${made}; ${count}`;
}

/** Uma linha da atribuição, com o nome que a tela mostra. */
export type ContributionLine = { label: string; contribution: number };

/** Uma linha negativa só entra no título quando tira pelo menos isto (em p.p.). */
export const TITLE_NEGATIVE_PP = { classes: 0.5, assets: 0.1 } as const;

/**
 * O título de "De onde veio o retorno": quem mais contribuiu e o total da
 * carteira ("Ações Nacionais trouxe 4,10 p.p. dos 11,40% da carteira em 12
 * meses"), e quem mais tirou, quando tirou pelo menos `negative` p.p. (";
 * Criptomoedas tirou 0,90 p.p."). Na queda, quem mais tirou vem primeiro ("A
 * carteira caiu 3,10% em 12 meses; Criptomoedas tirou 4,20 p.p."). É fato
 * sobre o período, nunca ranking de "melhor ativo". Sem linha ou sem dia
 * medido, só o que o gráfico é.
 */
export function attributionTitle(
  lines: readonly ContributionLine[],
  total: number | null,
  period: PerformancePeriod,
  window: Performance["window"],
  negative: number,
): string {
  const span = periodPhrase(period, window);
  const fallback = `De onde veio a rentabilidade ${span}`;
  if (total === null || lines.length === 0 || !window || window.from === window.to) return fallback;
  const sorted = [...lines].sort((a, b) => b.contribution - a.contribution);
  const top = sorted[0];
  const bottom = sorted.at(-1);
  if (!top || !bottom) return fallback;
  const gave = (line: ContributionLine) => `${line.label} trouxe ${formatPoints(line.contribution, 2)}`;
  const took = (line: ContributionLine) => `${line.label} tirou ${formatPoints(Math.abs(line.contribution), 2)}`;
  if (direction(total) === "down") {
    const fall = `A carteira caiu ${formatPercent(Math.abs(total), 2)} ${span}`;
    if (direction(bottom.contribution) !== "down") return fall;
    const extra = direction(top.contribution) === "up" ? `; ${gave(top)}` : "";
    return `${fall}; ${took(bottom)}${extra}`;
  }
  if (direction(top.contribution) !== "up") return fallback;
  const lead = `${gave(top)} dos ${formatPercent(total, 2)} da carteira ${span}`;
  return bottom.contribution <= -negative ? `${lead}; ${took(bottom)}` : lead;
}

/** O valor de exemplo de "O seu número": "cada R$ 100". */
const SAMPLE = 100;

/**
 * "O seu número" da contribuição (docs/design.md, "Como ler"): a rentabilidade
 * e as contribuições em dinheiro de exemplo, porque ponto percentual é
 * exatamente isso ("Cada R$ 100,00 que estava na carteira no começo virou
 * R$ 113,95 em 12 meses; dos R$ 13,95 de ganho, R$ 5,61 vieram de Renda Fixa,
 * e Criptomoedas tirou R$ 0,56."). Na queda, quem mais tirou vem primeiro. O
 * exemplo é sobre R$ 100, nunca sobre o patrimônio; ainda assim passa por
 * `useMoney()`: com o olho fechado a frase sai em percentual e pontos, sem R$.
 * Sem linha ou sem dia medido, `null`.
 */
export function attributionReading(
  lines: readonly ContributionLine[],
  total: number | null,
  period: PerformancePeriod,
  window: Performance["window"],
  money: Money,
): string | null {
  if (total === null || lines.length === 0 || !window || window.from === window.to) return null;
  const sorted = [...lines].sort((a, b) => b.contribution - a.contribution);
  const top = sorted[0];
  const bottom = sorted.at(-1);
  if (!top || !bottom) return null;
  const span = periodPhrase(period, window);
  const amount = (points: number) => (money.hidden ? formatPoints(Math.abs(points), 2) : money.brl((SAMPLE * Math.abs(points)) / 100));
  const gave = direction(top.contribution) === "up" ? top : null;
  const took = direction(bottom.contribution) === "down" ? bottom : null;
  const fell = direction(total) === "down";
  const head = money.hidden
    ? `A carteira ${fell ? "caiu" : "rendeu"} ${formatPercent(Math.abs(total), 2)} ${span}`
    : `Cada ${money.brl(SAMPLE)} que estava na carteira no começo virou ${money.brl(SAMPLE + total)} ${span}`;
  // "0,90 p.p." já termina em ponto: a frase não ganha outro.
  const sentence = (text: string) => (text.endsWith(".") ? text : `${text}.`);
  if (fell) {
    if (!took) return sentence(head);
    const back = gave ? `, e ${gave.label} devolveu ${amount(gave.contribution)}` : "";
    return sentence(`${head}; ${took.label} tirou ${amount(took.contribution)}${back}`);
  }
  if (!gave) return sentence(head);
  const share = money.hidden
    ? `${amount(gave.contribution)} vieram de ${gave.label}`
    : `dos ${amount(total)} de ganho, ${amount(gave.contribution)} vieram de ${gave.label}`;
  const minus = took ? `, e ${took.label} tirou ${amount(took.contribution)}` : "";
  return sentence(`${head}; ${share}${minus}`);
}
