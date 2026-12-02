import type { Figure } from "../../api/fundamentalsTypes";
import type { UsFfo, UsFundamentals } from "../../api/usFundamentalsTypes";
import { isoDay } from "../../lib/dates";
import { formatDay, formatMultiple, formatPercent } from "../../lib/format";

/**
 * "O seu número" do FFO de um REIT: o P/FFO e quanto do FFO virou dividendo,
 * escritos (sem "barato", "caro", "seguro"). `undefined` sem o FFO.
 */
export function ffoStory(ffo: UsFfo, priceToFfo: Figure): string | undefined {
  if (ffo.value.value === null) return undefined;
  if (ffo.value.value <= 0) return "O FFO dos 12 meses ficou negativo: a operação dos imóveis não cobriu as despesas no período.";
  const parts: string[] = [];
  if (priceToFfo.value !== null) {
    parts.push(`O REIT vale em bolsa ${formatMultiple(priceToFfo.value, 1)} o FFO dos 12 meses`);
  }
  const payout = ffo.dividends_to_ffo.value;
  if (payout !== null) {
    const share = formatPercent(payout * 100, 0);
    parts.push(payout > 1 ? `pagou em dividendos ${share} do FFO, mais do que a operação gerou` : `pagou em dividendos ${share} do FFO`);
  }
  if (parts.length === 0) return undefined;
  const text = parts.join(" e ");
  return `${text.charAt(0).toUpperCase()}${text.slice(1)}.`;
}

/**
 * Por que as contas por ação e o valor de mercado de um papel dos EUA estão
 * sem número, numa frase com o nome do problema: classes de ação, ADR, ou a
 * contagem que falta. `null` quando a contagem serve.
 */
export function usSharesNote(us: UsFundamentals): string | null {
  switch (us.shares.gap) {
    case "share_classes":
      return `Mais de uma classe de ação listada (${us.shares.other_classes.join(", ")} além desta): o valor de mercado, o P/L e o P/VP pelo preço de uma classe enganariam, e ficam sem número.`;
    case "foreign_issuer":
      return "Emissor estrangeiro (entrega 20-F à SEC): o papel nos EUA costuma ser um ADR, e a SEC não publica quantas ações cada ADR representa; as contas por ação e o valor de mercado ficam sem número. ROE, margens e crescimento valem.";
    case "no_shares":
      return "A SEC não trouxe a contagem de ações: as contas por ação e o valor de mercado ficam sem número.";
    default:
      return null;
  }
}

/** De onde vêm os números de uma empresa dos EUA: a SEC, o documento e a conferência. */
export function usSourceLine(us: UsFundamentals): string {
  const checked = us.synced_at ? ` · conferido em ${formatDay(us.synced_at)}` : "";
  const doc = us.latest ? `, ${us.latest.form} de ${isoDay(us.latest.period_end, true)}` : "";
  const currency = us.currency === "USD" ? "valores em dólar" : `valores em ${us.currency}, a moeda do balanço`;
  return `Fonte: SEC (EDGAR, dado XBRL)${doc}${checked}; ${currency}; preço do Yahoo.`;
}
