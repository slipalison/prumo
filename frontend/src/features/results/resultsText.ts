import type { Change, CompanyResults, Comparison, FundMonth, Quarter, TopLine } from "../../api/resultsTypes";
import { MONTH_SHORT } from "../../lib/dates";
import { formatSignedPercent, formatSignedPoints } from "../../lib/format";
import { GAP_TEXT } from "../fundamentals/fundamentalsText";

const parts = (iso: string) => iso.split("-").map(Number) as [number, number, number];

type QuarterDates = Pick<Quarter, "fiscal_quarter" | "period_start" | "period_end">;

/** O exercício é o ano civil quando o trimestre termina no mês 3 × o número dele. */
function calendar(q: QuarterDates): boolean {
  return parts(q.period_end)[1] === q.fiscal_quarter * 3;
}

/** "3º tri 2026"; com exercício fora do ano civil, os meses: "jul–set/2026". */
export function quarterLabel(q: QuarterDates): string {
  const [year, month] = parts(q.period_end);
  if (calendar(q)) return `${q.fiscal_quarter}º tri ${year}`;
  const start = parts(q.period_start)[1];
  return `${MONTH_SHORT[start - 1]}–${MONTH_SHORT[month - 1]}/${year}`;
}

/** "3T26" no eixo; fora do ano civil, o mês do fim: "set/26". */
export function quarterShort(q: QuarterDates): string {
  const [year, month] = parts(q.period_end);
  const yy = String(year).slice(2);
  return calendar(q) ? `${q.fiscal_quarter}T${yy}` : `${MONTH_SHORT[month - 1]}/${yy}`;
}

/** O nome da linha de cima, pelo plano de contas. */
export const TOP_LINE_LABEL: Record<TopLine, string> = {
  revenue: "Receita líquida",
  intermediation_result: "Resultado bruto da intermediação",
  insurance_result: "Resultado bruto de seguros",
  unknown: "Linha de cima",
};

/** A linha de cima em minúsculas, para o meio da frase. */
const TOP_LINE_WORD: Record<TopLine, string> = {
  revenue: "receita",
  intermediation_result: "resultado da intermediação",
  insurance_result: "resultado de seguros",
  unknown: "linha de cima",
};

export type Tone = "up" | "down" | "neutral" | "missing";

/** O que a tela escreve para uma variação: o texto (sempre), o tom (só reforça) e o porquê de faltar. */
export type ChangeView = { text: string; tone: Tone; hint: string | null };

/** `+25,0%` / `−3,2%`, de uma fração. */
export function signedPercent(fraction: number): string {
  return formatSignedPercent(fraction * 100, 1);
}

const PROFIT_LABEL = {
  left_loss: "saiu do prejuízo",
  entered_loss: "entrou no prejuízo",
  smaller_loss: "prejuízo menor",
  larger_loss: "prejuízo maior",
} as const;

const TOP_LABEL = {
  left_loss: "saiu do negativo",
  entered_loss: "ficou negativo",
  smaller_loss: "negativo menor",
  larger_loss: "negativo maior",
} as const;

/** O tom de um percentual: subiu, caiu ou ficou igual. */
function percentTone(value: number): Tone {
  if (value > 0) return "up";
  if (value < 0) return "down";
  return "neutral";
}

/**
 * A variação em palavras. Com a base positiva, o percentual; com prejuízo numa
 * das pontas, o rótulo ("saiu do prejuízo", "prejuízo menor"...), nunca um
 * percentual sobre base negativa.
 */
export function changeView(change: Change, line: "profit" | "top"): ChangeView {
  switch (change.kind) {
    case "percent": {
      const value = change.value ?? 0;
      return { text: signedPercent(value), tone: percentTone(value), hint: null };
    }
    case "left_loss":
    case "smaller_loss":
      return { text: (line === "profit" ? PROFIT_LABEL : TOP_LABEL)[change.kind], tone: "up", hint: null };
    case "entered_loss":
    case "larger_loss":
      return { text: (line === "profit" ? PROFIT_LABEL : TOP_LABEL)[change.kind], tone: "down", hint: null };
    case "unchanged":
      return { text: "igual", tone: "neutral", hint: null };
    case "no_base":
      return { text: "sem base", tone: "neutral", hint: "O trimestre comparado tem zero: não há variação a dizer." };
    case "missing":
      return { text: "—", tone: "missing", hint: change.gap ? GAP_TEXT[change.gap] : "sem número" };
  }
}

/** A diferença de margem em pontos, de uma fração: `+1,2 p.p.`. */
export function pointsText(fraction: number): string {
  return formatSignedPoints(fraction * 100, 1);
}

export type BubbleMode = "year_ago" | "previous_quarter";

export const MODE_LABEL: Record<BubbleMode, string> = {
  year_ago: "contra o mesmo trimestre do ano anterior",
  previous_quarter: "contra o trimestre anterior",
};

/** A comparação do modo escolhido. */
export function comparisonOf(company: CompanyResults, mode: BubbleMode): Comparison | null {
  return mode === "year_ago" ? company.year_ago : company.previous_quarter;
}

/** A variação em fração quando há percentual (igual é zero); com rótulo, nenhuma. As bolhas e a ordem usam a mesma. */
export function percentOf(change: Change): number | null {
  if (change.kind === "percent") return change.value;
  return change.kind === "unchanged" ? 0 : null;
}

/** As duas variações em fração, quando as duas têm percentual; senão, por que a empresa fica fora do gráfico. */
export function bubblePoint(
  company: CompanyResults,
  mode: BubbleMode,
): { x: number; y: number } | { out: string } {
  const comparison = comparisonOf(company, mode);
  if (!comparison) {
    return { out: mode === "year_ago" ? "sem o trimestre de um ano antes" : "sem o trimestre anterior" };
  }
  const x = percentOf(comparison.net_income);
  const y = percentOf(comparison.top_line);
  if (x === null) return { out: `lucro: ${changeView(comparison.net_income, "profit").text.replace("—", "sem número")}` };
  if (y === null) {
    return {
      out: `${TOP_LINE_WORD[company.top_line]}: ${changeView(comparison.top_line, "top").text.replace("—", "sem número")}`,
    };
  }
  return { x, y };
}

/**
 * O eixo de uma variação: de −`cap` a `cap` no máximo (200%), sempre com o
 * zero, e com folga. Quem passa do teto fica na borda, com o número escrito.
 */
export function axisDomain(values: number[], cap = 2): [number, number] {
  const lo = Math.max(-cap, Math.min(-0.1, ...values));
  const hi = Math.min(cap, Math.max(0.1, ...values));
  const pad = (hi - lo) * 0.08;
  return [lo - pad, hi + pad];
}

/** Um mês da série das barrinhas: o do informe, ou um que faltou entre dois informes (`filed: false`). */
/** A média dos valores com número; `null` sem nenhum (a "Média do período" dos FIIs, na célula e na ordem). */
export function averageOf(values: ReadonlyArray<number | null>): number | null {
  const known = values.filter((v): v is number => v !== null);
  return known.length === 0 ? null : known.reduce((a, b) => a + b, 0) / known.length;
}

export type SeriesMonth = FundMonth & { filed: boolean };

/** `2026-10-01` → o mês seguinte, `2026-11-01`. */
function nextMonth(iso: string): string {
  const [year, month] = iso.split("-").map(Number) as [number, number];
  return month === 12 ? `${year + 1}-01-01` : `${year}-${String(month + 1).padStart(2, "0")}-01`;
}

/**
 * Os meses do primeiro ao último informe, sem pular nenhum: o mês que não
 * veio no informe entra sem número, para o eixo do tempo não encolher e o
 * buraco ficar à vista.
 */
export function monthSeries(months: readonly FundMonth[]): SeriesMonth[] {
  const filed = new Map(months.map((m) => [m.reference_date.slice(0, 7), m]));
  const first = months[0]?.reference_date;
  const last = months.at(-1)?.reference_date;
  if (!first || !last) return [];
  const series: SeriesMonth[] = [];
  for (let at = `${first.slice(0, 7)}-01`; at.slice(0, 7) <= last.slice(0, 7) && series.length < 240; at = nextMonth(at)) {
    const found = filed.get(at.slice(0, 7));
    series.push(
      found
        ? { ...found, filed: true }
        : { reference_date: at, nav_per_share: { value: null, gap: null }, dividend_yield: { value: null, gap: null }, filed: false },
    );
  }
  return series;
}
