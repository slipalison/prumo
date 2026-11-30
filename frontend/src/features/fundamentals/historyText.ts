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
