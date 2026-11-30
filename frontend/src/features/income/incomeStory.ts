import type { IncomeMonth } from "../../api/incomeTypes";
import { isoMonthLabel } from "../../lib/dates";
import { plural } from "../../lib/format";
import type { Money } from "../../lib/money";

/*
 * Os títulos-conclusão da Renda (docs/design.md, "Gráficos e números"). Cada
 * um é uma regra pura sobre o dado da tela; todo R$ passa pelos formatadores da
 * tela (`Money`), então com o olho fechado o título sai com a máscara.
 */

/** Os meses fechados: antes do mês de hoje (o de hoje ainda recebe e tem o a receber). */
export function closedMonths(months: readonly IncomeMonth[], today: string): IncomeMonth[] {
  const current = today.slice(0, 7);
  return months.filter((m) => m.month < current);
}

/** Os meses fechados em que o recebido chegou à meta. */
export function monthsAtGoal(months: readonly IncomeMonth[], today: string, goal: number): Set<string> {
  return new Set(closedMonths(months, today).filter((m) => m.received >= goal).map((m) => m.month));
}

/** O maior e o menor mês fechado (o primeiro deles, no empate). */
export function monthRange(months: readonly IncomeMonth[], today: string): { min: IncomeMonth; max: IncomeMonth } | null {
  const closed = closedMonths(months, today);
  const first = closed[0];
  if (!first) return null;
  let min = first;
  let max = first;
  for (const m of closed) {
    if (m.received < min.received) min = m;
    if (m.received > max.received) max = m;
  }
  return { min, max };
}

function goalTitle(reached: number, total: number, goal: string): string {
  if (total === 1) return reached === 1 ? `O único mês fechado chegou à meta de ${goal}` : `O único mês fechado não chegou à meta de ${goal}`;
  if (reached === total) return `Todos os ${total} meses fechados chegaram à meta de ${goal}`;
  if (reached === 0) return `Nenhum dos ${total} meses fechados chegou à meta de ${goal}`;
  return `${reached} dos ${total} meses fechados ${plural(reached, ["chegou", "chegaram"])} à meta de ${goal}`;
}

/**
 * O título do "Mês a mês": com meta, em quantos meses fechados o recebido
 * chegou a ela ("5 dos 11 meses fechados chegaram à meta de R$ 500,00"); sem
 * meta, quantos ficaram sem provento ou, se nenhum, de quanto a quanto a renda
 * variou. Sem mês fechado, só o que o gráfico é.
 */
export function monthlyTitle(months: readonly IncomeMonth[], today: string, goal: number | null, money: Money): string {
  const closed = closedMonths(months, today);
  const total = closed.length;
  if (total === 0) return "Renda por mês";
  if (closed.every((m) => m.received <= 0)) {
    return total === 1 ? "O único mês fechado ficou sem provento" : `Nenhum provento nos ${total} meses fechados`;
  }
  if (goal !== null && goal > 0) {
    return goalTitle(closed.filter((m) => m.received >= goal).length, total, money.compact(goal));
  }
  const empty = closed.filter((m) => m.received <= 0).length;
  if (empty > 0) {
    return `${empty} dos ${total} meses fechados ${plural(empty, ["ficou", "ficaram"])} sem provento`;
  }
  const range = monthRange(months, today);
  if (!range || total === 1) return `A renda foi de ${money.compact(closed[0]?.received ?? 0)} no mês fechado`;
  return `A renda foi de ${money.compact(range.min.received)} a ${money.compact(range.max.received)} por mês nos ${total} meses fechados`;
}

/** O que o gráfico mede, sob o título: "Proventos líquidos por mês, de dez/2025 a nov/2026". */
export function monthlySubtitle(months: readonly IncomeMonth[]): string {
  const first = months[0];
  const last = months.at(-1);
  if (!first || !last) return "Proventos líquidos por mês";
  return `Proventos líquidos por mês, de ${isoMonthLabel(first.month)} a ${isoMonthLabel(last.month)}`;
}
