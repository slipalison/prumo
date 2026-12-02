import type { Money } from "./money";

/**
 * Dinheiro numa moeda que não é o real (o balanço de uma empresa dos EUA vem
 * em dólar; o de um emissor estrangeiro, na moeda dele). Passa pela mesma
 * máscara do olho fechado: com os valores ocultos, sai `US$ ••••`. Em real,
 * são os formatadores de sempre (`useMoney`).
 */
export type CurrencyMoney = {
  /** O código ISO (`USD`, `BRL`, `EUR`). */
  currency: string;
  /** `US$ 1,2 bi`: para receita, lucro, valor de mercado. */
  compact: (value: number) => string;
  /** `US$ 7,50`: para o valor por ação (até 4 casas). */
  perShare: (value: number) => string;
};

/** O menos tipográfico (U+2212) no lugar do hífen do Intl. */
function minus(text: string): string {
  if (!text.startsWith("-")) return text;
  const rest = text.slice(1);
  return /[1-9]/.test(rest) ? `−${rest}` : rest;
}

function formatter(currency: string, options: Intl.NumberFormatOptions): Intl.NumberFormat {
  try {
    return new Intl.NumberFormat("pt-BR", { style: "currency", currency, ...options });
  } catch {
    // Código que o navegador não conhece: o número com o código ao lado.
    return new Intl.NumberFormat("pt-BR", options);
  }
}

/** O símbolo da moeda como a tela escreve (`US$`, `R$`, `€`). */
export function currencySymbol(currency: string): string {
  const part = formatter(currency, {}).formatToParts(0).find((p) => p.type === "currency");
  return part?.value ?? currency;
}

/** Os formatadores de `currency` com a máscara de `money`. */
export function moneyIn(money: Money, currency: string): CurrencyMoney {
  if (currency === "BRL") {
    return { currency, compact: money.compact, perShare: money.brl };
  }
  const mask = `${currencySymbol(currency)} ••••`;
  if (money.hidden) {
    return { currency, compact: () => mask, perShare: () => mask };
  }
  const compact = formatter(currency, { notation: "compact", maximumFractionDigits: 1 });
  const full = formatter(currency, { minimumFractionDigits: 2, maximumFractionDigits: 2 });
  const fine = formatter(currency, { minimumFractionDigits: 2, maximumFractionDigits: 4 });
  const safe = (value: number) => (Number.isFinite(value) ? value : 0);
  return {
    currency,
    compact: (value) => minus((Math.abs(value) < 1000 ? full : compact).format(safe(value))),
    perShare: (value) => minus(fine.format(safe(value))),
  };
}
