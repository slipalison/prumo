import type { HistoryBucket } from "../api/incomeHistoryTypes";
import { shiftMonth } from "./incomeHistory";

/*
 * A renda de 12 meses, mês a mês (Renda › Histórico › "12 meses móveis"). A conta
 * é a mesma do "Recebido em 12 meses" do topo, repetida para cada mês: a soma do
 * recebido (sem o a receber) no mês e nos 11 anteriores. O servidor manda os
 * baldes mensais; o ponto de hoje é o `total_12m` do resumo e o de 12 meses
 * atrás, o `total_prev_12m`.
 */

/** Quantos meses tem a janela móvel. */
export const ROLLING_MONTHS = 12;

export type RollingPoint = {
  /** O mês em que a janela termina, `2026-11`. */
  month: string;
  /** O recebido nesse mês e nos 11 anteriores. */
  total: number;
};

const cents = (value: number) => Math.round(value * 100) / 100;

/**
 * A soma móvel de 12 meses de cada mês, do mais velho ao mês de hoje. Só entra o
 * mês cuja janela inteira está no livro (do primeiro balde em diante): meia
 * janela não se compara, a mesma regra do `total_prev_12m`. O a receber e os
 * meses depois de hoje ficam de fora.
 *
 * `buckets` são os baldes **mensais** do `/income/history`, sem buraco.
 */
export function rollingTwelve(buckets: readonly HistoryBucket[], today: string): RollingPoint[] {
  const current = today.slice(0, 7);
  const upToToday = buckets.filter((b) => b.start <= current);
  const points: RollingPoint[] = [];
  for (let end = ROLLING_MONTHS - 1; end < upToToday.length; end += 1) {
    const last = upToToday[end];
    if (!last) continue;
    const window = upToToday.slice(end - ROLLING_MONTHS + 1, end + 1);
    points.push({ month: last.start, total: cents(window.reduce((acc, b) => acc + b.received, 0)) });
  }
  return points;
}

/** O ponto 12 meses antes do último, quando o livro chega até lá. */
export function yearBefore(points: readonly RollingPoint[]): RollingPoint | null {
  const last = points.at(-1);
  if (!last) return null;
  const month = shiftMonth(last.month, -ROLLING_MONTHS);
  return points.find((p) => p.month === month) ?? null;
}

/**
 * O primeiro mês a partir do qual a soma não saiu mais de cima da meta anual
 * (meta por mês × 12), ou `null` se hoje ela ainda está abaixo.
 */
export function reachedGoalSince(points: readonly RollingPoint[], yearlyGoal: number): string | null {
  let since: string | null = null;
  for (const point of points) {
    if (point.total >= yearlyGoal) since ??= point.month;
    else since = null;
  }
  return since;
}
