import type { AssetTreasury, SecurityKind, TreasurySecurity, TreasuryValuation, ValuationGap } from "../../api/usTreasuryTypes";
import { isoDay } from "../../lib/dates";
import { formatUSD } from "../../lib/format";

export { cleanCusip, CUSIP_PROBLEM_TEXT, cusipCheckDigit, cusipProblem, type CusipProblem } from "../../lib/cusip";

/*
 * O texto do Treasury americano (docs/treasuries.md): o CUSIP conferido antes
 * de ir ao servidor, o nome de cada tipo, o título-conclusão da folha e o
 * "O seu número" do bloco de taxas. É fato, nunca conselho: diz quanto o
 * título rende pelo preço de hoje e o que a duration quer dizer, não o que
 * fazer com ele.
 */

/** O valor de face só vai em múltiplos de US$ 100, como o Tesouro americano emite. */
export function faceProblem(face: number): string | null {
  if (!Number.isFinite(face) || face < 0) return "Informe o valor de face em dólares.";
  if (face % 100 !== 0) return "O valor de face é em múltiplos de US$ 100.";
  return null;
}

export const KIND_LABEL: Record<SecurityKind, string> = {
  bill: "Treasury Bill",
  note: "Treasury Note",
  bond: "Treasury Bond",
  tips: "TIPS",
};

/** O que cada tipo é, numa linha. */
export const KIND_HINT: Record<SecurityKind, string> = {
  bill: "até 1 ano, sem cupom: comprado com desconto e pago a 100 no vencimento",
  note: "2 a 10 anos, cupom a cada seis meses",
  bond: "20 ou 30 anos, cupom a cada seis meses",
  tips: "protegido da inflação americana: principal corrigido e cupom sobre ele",
};

const percent = new Intl.NumberFormat("pt-BR", { minimumFractionDigits: 2, maximumFractionDigits: 3 });
const twoPlaces = new Intl.NumberFormat("pt-BR", { minimumFractionDigits: 2, maximumFractionDigits: 2 });
const price = new Intl.NumberFormat("pt-BR", { minimumFractionDigits: 2, maximumFractionDigits: 6 });
const ratio = new Intl.NumberFormat("pt-BR", { minimumFractionDigits: 5, maximumFractionDigits: 5 });

/** `4,375%`. */
export function rateText(value: number): string {
  return `${percent.format(value)}%`;
}

/** `99,812345` por US$ 100 de face (preço de mercado, sem máscara: não é dinheiro da pessoa). */
export function priceText(value: number): string {
  return price.format(value);
}

/** `1,00870`. */
export function ratioText(value: number): string {
  return ratio.format(value);
}

/** `4,45 anos`. */
export function yearsText(value: number): string {
  return `${twoPlaces.format(value)} ${value === 1 ? "ano" : "anos"}`;
}

/** O cupom em uma frase: `4,375% ao ano, pago a cada seis meses`; no Bill, que não tem. */
export function couponText(security: TreasurySecurity): string {
  if (security.kind === "bill") return "Sem cupom (desconto)";
  const base = `${rateText(security.coupon_rate)} ao ano, a cada seis meses`;
  return security.kind === "tips" ? `${base}, sobre o principal corrigido` : base;
}

/** Que taxa é o YTM de cada tipo. */
export function yieldKind(kind: SecurityKind): string {
  if (kind === "bill") return "taxa de investimento";
  if (kind === "tips") return "acima da inflação americana";
  return "em dólar";
}

/** O título-conclusão da folha: quanto rende pelo preço de hoje, ou por que não há preço. */
export function treasuryHeadline(data: Pick<AssetTreasury, "security" | "valuation" | "unavailable_reason">): string {
  const { security, valuation } = data;
  const maturity = isoDay(security.maturity, true);
  if (!valuation) return gapText(data.unavailable_reason ?? "no_curve", security);
  const real = security.kind === "tips" ? " acima da inflação americana" : "";
  return `Rende ${rateText(valuation.yield_percent)} ao ano${real} até ${maturity} pelo preço de hoje`;
}

/** Por que não há avaliação. */
export function gapText(reason: ValuationGap, security: TreasurySecurity): string {
  switch (reason) {
    case "matured":
      return `Venceu em ${isoDay(security.maturity, true)}: o principal volta e o resgate entra em Lançamentos`;
    case "missing_index_ratio":
      return "Sem o CPI de referência do dia: o Tesouro americano ainda não o publicou e o CPI-U de que ele sai ainda não está no BLS";
    case "out_of_range":
      return "A conta do preço não fechou com a curva de hoje";
    case "no_curve":
      return "Sem a curva do Tesouro americano ainda: o preço chega na próxima atualização";
  }
}

/** O "O seu número" do bloco de taxas: o YTM e o que a duration faz com o preço. */
export function rateReading(valuation: TreasuryValuation, kind: SecurityKind): string {
  const yieldPart = `Pelo preço de hoje, ${rateText(valuation.yield_percent)} ao ano até o vencimento (${yieldKind(kind)})`;
  if (valuation.modified_duration === null) return `${yieldPart}.`;
  const move = twoPlaces.format(valuation.modified_duration);
  return `${yieldPart}. Se a taxa subir 1 ponto percentual, o preço cai perto de ${move}%; se cair 1 ponto, sobe perto disso.`;
}

/** De onde veio o preço: a curva par do dia, interpolada no prazo que falta. */
export function sourceText(valuation: TreasuryValuation): string {
  const curve = valuation.curve === "real" ? "curva real (TIPS)" : "curva par";
  const end = valuation.extrapolated ? " O prazo fica fora da curva: vale a taxa da ponta mais próxima." : "";
  return `Preço pela ${curve} do Tesouro americano de ${isoDay(valuation.date, true)}, com a taxa do prazo que falta.${end}`;
}

/**
 * O index ratio do dia veio da fórmula (o Tesouro ainda não publicou o CPI de
 * referência dele): de onde saiu e que ele troca pelo oficial. `null` quando é
 * o publicado (ou fora do TIPS).
 */
export function ratioSourceText(valuation: TreasuryValuation): string | null {
  if (valuation.index_ratio_source !== "computed") return null;
  return `Index ratio de ${isoDay(valuation.date, true)} calculado pela regra do Tesouro americano com o CPI-U do BLS; troca pelo oficial quando o Tesouro publicar.`;
}

/** O principal no vencimento; no TIPS, com o piso da face. */
export function principalText(principal: number, face: number, kind: SecurityKind): string {
  if (kind !== "tips") return formatUSD(principal);
  return principal > face ? `${formatUSD(principal)} (corrigido)` : `${formatUSD(face)} (piso da face)`;
}
