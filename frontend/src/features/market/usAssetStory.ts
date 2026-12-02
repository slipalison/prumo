import type { UsAsset } from "../../api/usFundamentalsTypes";
import { moneyIn } from "../../lib/currency";
import { isoDay } from "../../lib/dates";
import { formatSignedPercent } from "../../lib/format";
import type { Money } from "../../lib/money";

/**
 * O resumo da página de um papel dos EUA: o preço em dólar, em reais e a
 * variação do dia, escritos ("AAPL está a US$ 200,00 (R$ 1.100,00), +1,20%
 * sobre o fechamento de 01/12/2026."). Sem cotação, diz que não há.
 */
export function usAssetSummary(asset: UsAsset, money: Money): string {
  const now = asset.now;
  if (!now) return `${asset.symbol}: sem cotação agora.`;
  const price = moneyIn(money, now.currency).perShare(now.price);
  const brl = now.currency === "USD" && asset.usd_brl ? ` (${money.brl(now.price * asset.usd_brl.rate)})` : "";
  const base = `${asset.symbol} está a ${price}${brl}`;
  if (now.day_change === null) return `${base}.`;
  const reference = now.previous_date ? `o fechamento de ${isoDay(now.previous_date, true)}` : "o fechamento anterior";
  return `${base}, ${formatSignedPercent(now.day_change * 100, 2)} sobre ${reference}.`;
}

/** Ticker da B3: quatro letras e um ou dois dígitos (`PETR4`, `KNRI11`). O resto é dos EUA. */
export function isB3Ticker(symbol: string): boolean {
  return /^[A-Z]{4}\d{1,2}$/.test(symbol.toUpperCase());
}
