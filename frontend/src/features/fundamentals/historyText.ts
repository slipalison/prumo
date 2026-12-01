import { formatMultiple, formatPercent } from "../../lib/format";
import type { Money } from "../../lib/money";
import type { IndicatorUnit } from "./historyStory";

/** O número de um indicador como texto (R$ pelo olho de ocultar valores). */
export function valueText(money: Money, unit: IndicatorUnit, value: number): string {
  switch (unit) {
    case "money":
      return money.compact(value);
    case "price":
      return money.brl(value);
    case "percent":
      return formatPercent(value * 100);
    case "multiple":
      return formatMultiple(value, 1);
    case "ratio":
      return value.toLocaleString("pt-BR", { minimumFractionDigits: 2, maximumFractionDigits: 2 });
  }
}

/** "2016 a 2025", ou o ano só. */
export function yearSpan(years: readonly number[]): string {
  const first = years[0];
  const last = years.at(-1);
  if (first === undefined || last === undefined) return "";
  return first === last ? `${first}` : `${first} a ${last}`;
}

/**
 * Os anos em blocos que cabem na largura (`fit` colunas de ano), o mais novo
 * primeiro, com o mesmo número de anos em cada bloco (8 e 8, não 11 e 5). No
 * máximo dois blocos: a tabela empilha em vez de rolar de lado e, se nem dois
 * blocos cabem, cada um rola por dentro (bem menos que a tabela inteira).
 */
export function yearBlocks<T>(years: readonly T[], fit: number): T[][] {
  if (years.length === 0) return [];
  const perRow = Math.max(1, fit);
  const count = Math.min(2, Math.ceil(years.length / perRow));
  const size = Math.ceil(years.length / count);
  const blocks: T[][] = [];
  for (let start = 0; start < years.length; start += size) blocks.push(years.slice(start, start + size));
  return blocks;
}
