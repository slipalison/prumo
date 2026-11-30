import type { NetWorth } from "../../api/performanceTypes";

/*
 * A ponte do patrimônio, mês a mês (docs/desempenho.md, "Patrimônio ×
 * aportado"): de quanto o patrimônio mudou em cada mês por aporte, por
 * mercado, e os proventos que a carteira pagou. Sai de `GET
 * /history/net-worth`: o aportado, o ganho e os proventos acumulados de cada
 * dia; a diferença entre o último dia de um mês e o do mês anterior é a ponte
 * do mês. Os meses somam a ponte do período (`summary`).
 */

export type BridgeMonth = {
  /** `AAAA-MM`. */
  month: string;
  /** O primeiro e o último dia medidos no mês. */
  from: string;
  to: string;
  /** O mês não está inteiro no período (a base no meio dele, ou o mês corrente). */
  partial: boolean;
  /** Aportes menos retiradas (negativo: resgatou mais do que pôs). */
  contributions: number;
  /** O que o preço fez com o dinheiro. */
  market: number;
  /** Proventos recebidos (saíram da carteira para a pessoa). */
  income: number;
  /** Aporte + mercado + proventos. */
  total: number;
};

const cents = (value: number) => Math.round(value * 100) / 100;

function lastDayOf(month: string): string {
  const [year, m] = month.split("-").map(Number);
  const last = new Date(Date.UTC(year ?? 0, m ?? 1, 0)).getUTCDate();
  return `${month}-${String(last).padStart(2, "0")}`;
}

/** O último dia do mês anterior a `month` (`AAAA-MM`). */
function dayBefore(month: string): string {
  const [year, m] = month.split("-").map(Number);
  const date = new Date(Date.UTC(year ?? 0, (m ?? 1) - 1, 0));
  return date.toISOString().slice(0, 10);
}

/**
 * Os meses do período. Com base (`summary.from`), o primeiro ponto é o
 * fechamento de base e os meses começam no dia seguinte; sem base (o período
 * começa do zero), o primeiro mês parte do zero de antes do primeiro
 * lançamento.
 */
export function bridgeMonths(worth: NetWorth): BridgeMonth[] {
  const [first, ...rest] = worth.points;
  if (!first) return [];
  const fromZero = !worth.summary?.from;
  let anchor = fromZero ? { date: null as string | null, invested: 0, gain: 0, income: 0 } : first;
  const measured = fromZero ? worth.points : rest;
  const groups = new Map<string, typeof measured>();
  for (const point of measured) {
    const key = point.date.slice(0, 7);
    const group = groups.get(key);
    if (group) group.push(point);
    else groups.set(key, [point]);
  }
  const months: BridgeMonth[] = [];
  for (const [month, points] of groups) {
    const start = points[0];
    const end = points.at(-1);
    if (!start || !end) continue;
    const contributions = cents(end.invested - anchor.invested);
    const market = cents(end.gain - anchor.gain);
    const income = cents(end.income - anchor.income);
    months.push({
      month,
      from: start.date,
      to: end.date,
      // Inteiro: mede do fim do mês anterior (ou, do zero, desde o dia 1º) até o último dia do mês.
      partial:
        (anchor.date === null ? !start.date.endsWith("-01") : anchor.date !== dayBefore(month)) ||
        end.date !== lastDayOf(month),
      contributions,
      market,
      income,
      total: cents(contributions + market + income),
    });
    anchor = end;
  }
  return months;
}
