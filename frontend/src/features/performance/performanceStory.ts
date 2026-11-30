import type { Performance, PerformancePeriod } from "../../api/performanceTypes";
import { isoDay } from "../../lib/dates";
import { formatPercent, formatSignedPercent } from "../../lib/format";
import { percentOf } from "../../lib/story";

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
  const cdi = perf.benchmarks.find((b) => b.code === "cdi")?.return_percent ?? null;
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
