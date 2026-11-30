import type {
  BenchmarkCode,
  ClassesPerformance,
  NetWorthBridge,
  Performance,
  PerformancePeriod,
} from "../../api/performanceTypes";
import { CLASS_META } from "../../lib/assetClasses";
import { isoDay } from "../../lib/dates";
import { formatPercent, formatSignedPercent } from "../../lib/format";
import type { Money } from "../../lib/money";
import { direction, percentOf, relationWord } from "../../lib/story";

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

/**
 * Quanto `value` rendeu a mais (ou a menos) que `reference` no mesmo período,
 * em %: a diferença composta de docs/desempenho.md, `(1 + a) / (1 + b) − 1`
 * (a mesma do "acima do CDI" que o servidor manda para 12 meses e desde o
 * início). Sem um dos dois, ou com a referência que perdeu tudo, `null`.
 */
export function excessOver(value: number | null | undefined, reference: number | null | undefined): number | null {
  if (value === null || value === undefined || reference === null || reference === undefined) return null;
  const base = 1 + reference / 100;
  if (!Number.isFinite(value) || !Number.isFinite(reference) || base <= 0) return null;
  return ((1 + value / 100) / base - 1) * 100;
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

/** O que o gráfico mede, sob o título: "Rentabilidade acumulada, de 25/11/2025 a 25/11/2026". */
export function returnSubtitle(perf: Performance): string {
  if (!perf.window) return "Rentabilidade acumulada no período";
  return `Rentabilidade acumulada, de ${isoDay(perf.window.from, true)} a ${isoDay(perf.window.to, true)}`;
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
