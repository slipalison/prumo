import type { AllocationPoint } from "../../api/allocationHistoryTypes";
import type { IncomeSummary } from "../../api/incomeTypes";
import type { Performance, PerformancePeriod } from "../../api/performanceTypes";
import type { Risk } from "../../api/riskTypes";
import { CLASS_META } from "../../lib/assetClasses";
import { isoDay, isoMonthLabel } from "../../lib/dates";
import { formatPercent, formatSignedPercent, plural } from "../../lib/format";
import type { RollingPoint } from "../../lib/incomeRolling";
import type { Money } from "../../lib/money";
import { excessOver, percentOf, type Better } from "../../lib/story";
import { CHANGE_EPSILON, changePercent } from "../income/incomeStory";
import {
  againstStart,
  classesWithTarget,
  concentrationSeries,
  distanceSeries,
  hasHistory,
  monthGrid,
  plainNumber,
  summedDistance,
} from "../portfolio/allocationStory";
import { gapPhrase, isOnTarget, points as pointsText } from "../portfolio/portfolioStory";
import { formatVolatility, WINDOW_PARAM } from "../risk/riskFormat";
import { drawdownNow, sideOf, volatilityRelation } from "../risk/riskStory";
import { cdiReturn, periodPhrase } from "./performanceStory";

/*
 * Os sinais vitais (docs/desempenho.md, "Sinais vitais"): seis números do
 * último ano, cada um pela regra da visão que o detalha, e a frase que os
 * junta. Funções puras sobre os dados que as telas já pedem: o número da faixa
 * é o mesmo da visão, porque sai da mesma conta (e do mesmo `/risk`,
 * `/performance`, `/history/allocation` e `/income/*`).
 */

export type VitalId = "return" | "volatility" | "drawdown" | "goal" | "concentration" | "income";

/** A comparação do número: com seta e tom (`Delta`) ou só em palavras (p.p. e contagens não levam seta). */
export type Compare =
  | {
      kind: "delta";
      value: number;
      format: (magnitude: number) => string;
      reference: string;
      better: Better;
      epsilon?: number;
      equal?: string;
      note?: string;
    }
  | { kind: "text"; text: string };

/** Para onde o número leva: outra tela (`route`) ou um painel desta (`panel`, o `id` dele). */
export type VitalLink = { text: string; route: string } | { text: string; panel: string };

export type VitalSign = {
  id: VitalId;
  label: string;
  /** A explicação, no ⓘ do rótulo. Sem valor em reais. */
  info: string;
  value: string;
  compare: Compare | null;
  /** O que falta ou o que completa o número, em linhas curtas. */
  notes: string[];
  /** A série da janela, para o traço. Vazia quando ela não existe. */
  series: Array<number | null>;
  /** Um valor que a escala do traço precisa conter (o zero da queda). */
  baseline?: number;
  link: VitalLink;
};

/** O que a faixa mostra no lugar do número quando ele não existe. */
export const NO_VALUE = "—";

/** O `id` do painel da rentabilidade, na tela Desempenho. */
export const RETURN_PANEL = "painel-rentabilidade";

/** A janela dos sinais vitais: sempre os últimos 12 meses, seja qual for o chip da tela. */
export const VITALS_PERIOD = "12m" satisfies PerformancePeriod;
/** O Risco na janela dos sinais vitais (a tela lembra a última janela escolhida; o link diz a dele). */
export const RISK_ROUTE = `#/desempenho/risco?${WINDOW_PARAM}=${VITALS_PERIOD}`;
/** A distância da meta no tempo e a concentração moram em Carteira › Composição. */
export const PORTFOLIO_ROUTE = "#/carteira/composicao";
export const INCOME_ROUTE = "#/renda";

const capitalize = (text: string) => text.charAt(0).toUpperCase() + text.slice(1);

/** O traço da renda: 12 meses para trás mais o de hoje. */
const TRAIL_POINTS = 13;

const EMPTY_HISTORY = "O histórico aparece quando a carteira tiver fotos de dois meses diferentes.";

// ───────────────────────── rentabilidade × CDI ─────────────────────────

/** `96% do CDI`; a carteira no negativo (ou sem CDI que subiu) diz o próprio retorno. */
function returnValue(perf: Performance): string {
  const value = perf.return_percent ?? 0;
  const ratio = value >= 0 ? percentOf(value, cdiReturn(perf)) : null;
  return ratio === null ? formatSignedPercent(value, 2) : `${formatPercent(ratio, 0)} do CDI`;
}

/** A rentabilidade dos últimos 12 meses contra o CDI (a mesma conta do primeiro número da faixa da tela). */
export function returnSign(perf: Performance): VitalSign {
  const base = {
    id: "return" as const,
    label: "Rentabilidade",
    info: "A rentabilidade da carteira em 12 meses pelo método de cotas (o aporte não conta como ganho) contra o CDI do mesmo período. O traço é a rentabilidade acumulada, dia a dia.",
    link: { text: "Ver no gráfico de rentabilidade", panel: RETURN_PANEL },
  };
  const window = perf.window;
  if (perf.return_percent === null || !window || window.from === window.to) {
    return { ...base, value: NO_VALUE, compare: null, notes: ["A rentabilidade aparece com dois fechamentos."], series: [] };
  }
  const cdi = cdiReturn(perf);
  const excess = excessOver(perf.return_percent, cdi);
  const notes: string[] = [];
  if (cdi === null) notes.push("O CDI do período ainda não foi publicado.");
  else notes.push(`${formatSignedPercent(perf.return_percent, 2)} contra ${formatSignedPercent(cdi, 2)} do CDI`);
  if (periodPhrase("12m", window).startsWith("desde")) notes.push(`a série começa em ${isoDay(window.from, true)}`);
  return {
    ...base,
    value: returnValue(perf),
    compare:
      excess === null
        ? null
        : { kind: "delta", value: excess, format: (v) => formatPercent(v, 2), reference: "do CDI", better: "up", equal: "igual ao CDI" },
    notes,
    series: perf.points.map((p) => p.portfolio),
  };
}

// ───────────────────────── volatilidade × Ibovespa ─────────────────────────

/** A volatilidade da carteira contra a do Ibovespa, na janela de 12 meses do `/risk`. */
export function volatilitySign(risk: Risk): VitalSign {
  const base = {
    id: "volatility" as const,
    label: "Volatilidade",
    info: "Quanto a cota da carteira sobe e desce de um pregão para o outro, levado para o ano, contra o Ibovespa na mesma janela. O traço é a volatilidade dos últimos 63 pregões, dia a dia. Diz o tamanho da oscilação, não o sentido.",
    link: { text: "Ver a volatilidade no Risco", route: RISK_ROUTE },
  };
  const own = risk.portfolio?.volatility_percent ?? null;
  const series = sideOf(risk.rolling_volatility, "portfolio").length > 1 ? risk.rolling_volatility.map((p) => p.portfolio) : [];
  if (own === null) {
    const returns = risk.portfolio?.returns;
    const have = returns === undefined ? "" : ` (há ${returns})`;
    return {
      ...base,
      value: NO_VALUE,
      compare: null,
      notes: [`A volatilidade precisa de ${risk.limits.min_returns} pregões de série${have}.`],
      series,
    };
  }
  const index = risk.benchmark;
  const indexVol = index?.volatility_percent ?? null;
  const notes: string[] = [];
  if (risk.portfolio && !risk.portfolio.full_window) notes.push(`a série começa em ${isoDay(risk.portfolio.from, true)}`);
  if (index === null || indexVol === null) {
    notes.unshift("Ibovespa sem dado na janela.");
    return { ...base, value: formatVolatility(own), compare: null, notes, series };
  }
  return {
    ...base,
    value: formatVolatility(own),
    compare: {
      kind: "delta",
      value: own - indexVol,
      format: (v) => pointsText(v),
      reference: `do ${index.label}`,
      better: "none",
      epsilon: 0.05,
      equal: `como o ${index.label}`,
      note: `(${formatPercent(indexVol, 1)})`,
    },
    notes,
    series,
  };
}

// ───────────────────────── queda desde o pico ─────────────────────────

/** Onde a carteira está hoje em relação ao maior valor da janela (a mesma conta do painel da queda). */
export function drawdownSign(risk: Risk): VitalSign {
  const base = {
    id: "drawdown" as const,
    label: "Queda desde o pico",
    info: "Quanto a cota da carteira está abaixo do maior valor que teve nos últimos 12 meses (0% é estar no pico). O traço é essa distância, pregão a pregão. Retrato do passado, não previsão.",
    link: { text: "Ver a queda no Risco", route: RISK_ROUTE },
    baseline: 0,
  };
  const now = drawdownNow(risk.drawdown_series);
  if (!now) {
    return {
      ...base,
      value: NO_VALUE,
      compare: null,
      notes: [`A queda precisa de ${risk.limits.min_returns} pregões de série na janela.`],
      series: [],
    };
  }
  const worst = risk.portfolio?.drawdown;
  const notes = [
    worst
      ? `a maior queda em 12 meses foi de ${formatPercent(Math.abs(worst.depth_percent), 2)}`
      : "a carteira não teve queda em 12 meses",
  ];
  return {
    ...base,
    value: now.atPeak ? "No pico" : formatSignedPercent(now.value, 2),
    compare: {
      kind: "text",
      text: now.atPeak ? `renovado em ${isoDay(now.date, true)}` : `abaixo do pico de ${isoDay(now.peak, true)}`,
    },
    notes,
    series: risk.drawdown_series.map((p) => p.portfolio),
  };
}

// ───────────────────────── distância somada até as metas ─────────────────────────

/**
 * A classe mais longe da meta no ponto, em palavras: "Renda Fixa está 34,8
 * p.p. acima da meta", sem artigo nas duas formas, como nos outros títulos do
 * app (um artigo fixo erra com o nome no plural ou no masculino: "a Ações
 * Internacionais"). `note` é a do cartão; `clause`, para dentro da frase do
 * topo, só muda o "todas" minúsculo. Todas na meta, ou sem meta, a frase diz
 * isso (ou `null`).
 */
export function leadingGap(point: AllocationPoint, form: "note" | "clause"): string | null {
  const lead = classesWithTarget(point)[0];
  if (!lead) return null;
  if (isOnTarget(lead.gap)) return form === "note" ? "Todas as classes com meta estão na meta" : "todas as classes com meta estão na meta";
  const name = CLASS_META[lead.assetClass].label;
  return `${name} está ${gapPhrase(lead.gap)} da meta`;
}

/** Σ |fatia − meta| ÷ 2 no último mês com foto, contra o primeiro da janela (a soma do painel da Carteira). */
export function goalSign(points: readonly AllocationPoint[]): VitalSign {
  const base = {
    id: "goal" as const,
    label: "Distância da meta",
    info: "Quanto da carteira teria de mudar de lugar para todas as classes chegarem na meta: Σ |fatia − meta| ÷ 2, no último mês com foto, contra o primeiro mês dos últimos 12. O traço é a soma mês a mês.",
    link: { text: "Ver as metas na Carteira", route: PORTFOLIO_ROUTE },
  };
  const first = points[0];
  const last = points.at(-1);
  if (!first || !last) return { ...base, value: NO_VALUE, compare: null, notes: [EMPTY_HISTORY], series: [] };
  if (classesWithTarget(last).length === 0) {
    return { ...base, value: NO_VALUE, compare: null, notes: ["Sem metas por classe. Defina em Metas."], series: [] };
  }
  const now = summedDistance(last);
  const notes = [leadingGap(last, "note") ?? ""].filter(Boolean);
  if (!hasHistory(points)) {
    return { ...base, value: pointsText(now), compare: null, notes: [...notes, "O caminho aparece com fotos de dois meses."], series: [] };
  }
  return {
    ...base,
    value: pointsText(now),
    compare: {
      kind: "text",
      text: againstStart(now, summedDistance(first), (m) => pointsText(m), isoMonthLabel(first.date), "a mesma"),
    },
    notes,
    series: distanceSeries(monthGrid(points)),
  };
}

// ───────────────────────── concentração ─────────────────────────

/** Quantos ativos de mesmo peso a carteira equivale, no último mês com foto (o número do painel da concentração). */
export function concentrationSign(points: readonly AllocationPoint[]): VitalSign {
  const base = {
    id: "concentration" as const,
    label: "Concentração",
    info: "Quantos ativos de mesmo peso dariam a concentração da carteira (1 ÷ Σ peso²): quanto menor, mais a carteira depende de poucos ativos. Comparada com o primeiro mês dos últimos 12; o traço é o número mês a mês.",
    link: { text: "Ver a concentração na Carteira", route: PORTFOLIO_ROUTE },
  };
  const grid = monthGrid(points);
  const series = concentrationSeries(grid);
  const firstIndex = series.findIndex((c) => c !== null);
  const first = series[firstIndex];
  const known = series.filter((c) => c !== null);
  const last = known.at(-1);
  if (!first || !last) return { ...base, value: NO_VALUE, compare: null, notes: [EMPTY_HISTORY], series: [] };
  const rounded = Math.round(last.effective * 10) / 10;
  const notes = [
    last.count === 1 ? "a carteira tem um ativo só" : `de mesmo peso; a maior posição pesa ${formatPercent(last.largest)}`,
  ];
  const long = known.length >= 2;
  return {
    ...base,
    value: `${plainNumber(last.effective)} ${plural(rounded, ["ativo", "ativos"])}`,
    compare: long
      ? {
          kind: "text",
          text: againstStart(last.effective, first.effective, plainNumber, isoMonthLabel(grid.dates[firstIndex] ?? ""), "o mesmo"),
        }
      : null,
    notes: long ? notes : [...notes, "O caminho aparece com fotos de dois meses."],
    series: long ? series.map((c) => c?.effective ?? null) : [],
  };
}

// ───────────────────────── renda de 12 meses ─────────────────────────

/**
 * O recebido nos 12 meses contra os 12 anteriores (o número do topo da Renda)
 * e a soma móvel mês a mês no traço. O valor passa pela máscara do olho; a
 * diferença é em %, fica à vista como na Renda.
 */
export function incomeSign(summary: IncomeSummary, rolling: readonly RollingPoint[] | null, money: Money): VitalSign {
  const base = {
    id: "income" as const,
    label: "Renda 12 meses",
    info: "O que a carteira pagou nos últimos 12 meses (líquido, pela data de pagamento) contra os 12 meses anteriores. O traço é a soma de 12 meses, mês a mês.",
    link: { text: "Ver a renda na Renda", route: INCOME_ROUTE },
  };
  const change = changePercent(summary.total_12m, summary.total_prev_12m);
  const notes: string[] = [];
  if (summary.total_12m <= 0) notes.push("Nenhum provento recebido em 12 meses.");
  else if (change === null) {
    notes.push(
      summary.total_prev_12m === null ? "O livro ainda não cobre os 12 meses anteriores." : "Não houve renda nos 12 meses anteriores.",
    );
  }
  return {
    ...base,
    value: money.compact(summary.total_12m),
    compare:
      change === null
        ? null
        : { kind: "delta", value: change, format: (v) => formatPercent(v, 0), reference: "dos 12 anteriores", better: "up", epsilon: CHANGE_EPSILON },
    notes,
    series: (rolling ?? []).slice(-TRAIL_POINTS).map((p) => p.total),
  };
}

// ───────────────────────── a frase ─────────────────────────

/** O retorno da carteira em palavras: "rendeu 96% do CDI", "caiu 3,20%" ou "rendeu +13,95%". */
function returnClause(perf: Performance | null | undefined): string | null {
  const value = perf?.return_percent;
  if (perf?.window == null || value == null || perf.window.from === perf.window.to) return null;
  if (value < 0) return `caiu ${formatPercent(Math.abs(value), 2)}`;
  const ratio = percentOf(value, cdiReturn(perf));
  return ratio === null ? `rendeu ${formatSignedPercent(value, 2)}` : `rendeu ${formatPercent(ratio, 0)} do CDI`;
}

/** A oscilação em palavras: "oscilou menos que o Ibovespa" (a razão pelas mesmas faixas do Risco). */
function volatilityClause(risk: Risk | null | undefined): string | null {
  const own = risk?.portfolio?.volatility_percent;
  if (risk == null || own == null) return null;
  const index = risk.benchmark;
  const relation = index?.volatility_percent == null ? null : volatilityRelation(own, index.volatility_percent);
  return relation && index ? `oscilou ${relation} ${index.label}` : `oscilou ${formatVolatility(own)}`;
}

/** A queda em palavras: "está no pico" ou "está 2,10% abaixo do pico". */
function drawdownClause(risk: Risk | null | undefined): string | null {
  const now = risk ? drawdownNow(risk.drawdown_series) : null;
  if (!now) return null;
  return now.atPeak ? "está no pico" : `está ${formatPercent(Math.abs(now.value), 2)} abaixo do pico`;
}

function joinClauses(clauses: readonly string[]): string {
  if (clauses.length <= 1) return clauses.join("");
  return `${clauses.slice(0, -1).join(", ")} e ${clauses.at(-1)}`;
}

export type VitalData = {
  performance?: Performance | null;
  risk?: Risk | null;
  allocation?: readonly AllocationPoint[] | null;
};

/**
 * A resposta do topo, montada pelas regras de cada número (sem nota nem
 * semáforo): "Em 12 meses, a carteira rendeu 96% do CDI, oscilou menos que o
 * Ibovespa e está 2,10% abaixo do pico; a Renda Fixa está 34,8 p.p. acima da
 * meta." Cada parte só entra se o dado existe; sem nenhuma, `null` (a tela diz
 * só o que a faixa é).
 */
export function vitalHeadline({ performance, risk, allocation }: VitalData): string | null {
  const clauses = [returnClause(performance), volatilityClause(risk), drawdownClause(risk)].filter(
    (c): c is string => c !== null,
  );
  const last = allocation?.at(-1);
  const goal = last ? leadingGap(last, "clause") : null;
  if (clauses.length === 0 && goal === null) return null;
  const span = capitalize(performance?.window ? periodPhrase("12m", performance.window) : "em 12 meses");
  if (clauses.length === 0) return `${span}, ${goal}.`;
  const head = `${span}, a carteira ${joinClauses(clauses)}`;
  return goal === null ? `${head}.` : `${head}; ${goal}.`;
}
