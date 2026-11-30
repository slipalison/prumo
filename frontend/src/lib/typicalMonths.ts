import type { TypicalAsset, TypicalCadence, TypicalMonth, TypicalTarget } from "../api/typicalMonthsTypes";
import { MONTH_NAMES } from "./dates";
import { plural } from "./format";
import type { Money } from "./money";

/*
 * Os meses em que o ativo costuma pagar (Renda › Calendário típico; folha do ativo).
 * A conta é do servidor (`domain/typical_months.rs`); aqui o nome, o texto e o nível
 * de cor de cada célula. É sempre o **histórico** ("pagou em 4 dos últimos 5 anos"),
 * nunca promessa.
 */

/** Quantos anos a janela olha quando o ativo tem histórico para todos. */
export const FULL_YEARS = 5;

/** Os cinco passos de cor do mapa de calor da Renda: de 1 (poucos anos) a 5 (todos). */
export const TYPICAL_LEVELS = 5;

/** O mês "costuma" pagar quando pagou em pelo menos metade dos anos que o histórico alcança. */
export function isUsual(month: Pick<TypicalMonth, "years_paid" | "years_observed">): boolean {
  return month.years_paid > 0 && month.years_paid * 2 >= month.years_observed;
}

/** O passo de cor de 0 (nunca pagou) a 5 (pagou em todos os anos observados). */
export function typicalLevel(month: Pick<TypicalMonth, "years_paid" | "years_observed">): number {
  if (month.years_paid <= 0 || month.years_observed <= 0) return 0;
  return Math.min(TYPICAL_LEVELS, Math.max(1, Math.ceil((month.years_paid / month.years_observed) * TYPICAL_LEVELS)));
}

/** O texto curto da célula: `4/5`, ou `–` quando nunca pagou nesse mês. */
export function ratioText(month: Pick<TypicalMonth, "years_paid" | "years_observed">): string {
  return month.years_paid === 0 ? "–" : `${month.years_paid}/${month.years_observed}`;
}

/** O rótulo de histórico, sem promessa: "pagou em 4 dos últimos 5 anos". */
export function historyPhrase(month: Pick<TypicalMonth, "years_paid" | "years_observed">): string {
  const { years_paid: paid, years_observed: observed } = month;
  if (observed <= 0) return "sem histórico nesse mês";
  if (observed === 1) return paid > 0 ? "pagou no único ano de histórico" : "não pagou no único ano de histórico";
  if (observed >= FULL_YEARS) return paid > 0 ? `pagou em ${paid} dos últimos ${observed} anos` : `não pagou em nenhum dos últimos ${observed} anos`;
  return paid > 0 ? `pagou em ${paid} dos ${observed} anos de histórico` : `não pagou em nenhum dos ${observed} anos de histórico`;
}

/** Quanto tempo de histórico: "5 anos", "2 anos e 8 meses", "8 meses". */
export function lengthText(months: number): string {
  const years = Math.floor(months / 12);
  const rest = months % 12;
  const y = `${years} ${plural(years, ["ano", "anos"])}`;
  const m = `${rest} ${plural(rest, ["mês", "meses"])}`;
  if (years === 0) return m;
  return rest === 0 ? y : `${y} e ${m}`;
}

/** O ativo tem menos de 5 anos de histórico fechado. */
export function isShort(asset: Pick<TypicalAsset, "history_months">): boolean {
  return asset.history_months !== null && asset.history_months < FULL_YEARS * 12;
}

/** A mudança de ritmo, só quando houve ("Pagava em 12 meses por ano; nos últimos 12 meses, em 2."). */
export function cadenceNote(cadence: TypicalCadence | null): string | null {
  if (!cadence?.changed || cadence.earlier_months === null) return null;
  const months = (n: number) => `${n} ${plural(n, ["mês", "meses"])}`;
  return `Pagava em ${months(cadence.earlier_months)} por ano; nos últimos 12 meses, em ${cadence.recent_months}.`;
}

/**
 * Tudo o que se sabe do mês, em uma frase para o leitor de tela e o balão: o
 * histórico, o valor típico por cota (bruto), o dia da data com e o ritmo de agora.
 * O valor passa por `money`: com o olho fechado sai mascarado.
 */
export function monthDetail(month: TypicalMonth, money: Money): string {
  const name = MONTH_NAMES[month.month - 1] ?? String(month.month);
  const parts = [`${name}: ${historyPhrase(month)}`];
  if (month.typical !== null) parts.push(`valor típico de ${money.brl(month.typical)} por cota, bruto`);
  if (month.typical_day !== null) parts.push(`data com por volta do dia ${month.typical_day}`);
  if (month.years_paid > 0) parts.push(month.paid_last_12m ? "pagou nos últimos 12 meses" : "não pagou nos últimos 12 meses");
  return parts.join("; ");
}

/** O que falta dizer de um ativo além da grade: histórico curto, mudança de ritmo, sem histórico. */
export function noteOf(asset: Pick<TypicalAsset, "status" | "history_months" | "cadence">): string[] {
  switch (asset.status) {
    case "pending":
      return ["o histórico ainda não chegou; o Prumo o busca em segundo plano."];
    case "no_payments":
      return ["não pagou provento nos últimos 5 anos, pela fonte."];
    case "unsupported":
      return [];
    case "ok": {
      const notes: string[] = [];
      if (isShort(asset) && asset.history_months !== null) {
        notes.push(`o histórico tem ${lengthText(asset.history_months)}: cada mês conta só os anos que existem.`);
      }
      const cadence = cadenceNote(asset.cadence);
      if (cadence) notes.push(cadence.charAt(0).toLowerCase() + cadence.slice(1));
      return notes;
    }
  }
}

/** As classes que pagam provento pela fonte; as outras (cripto, renda fixa) só se forem negociadas na B3. */
export function paysDividends({ assetClass, listedOnB3 = false }: TypicalTarget): boolean {
  return assetClass === "br_stocks" || assetClass === "br_reits" || assetClass === "intl_stocks" || assetClass === "us_reits" || listedOnB3;
}
