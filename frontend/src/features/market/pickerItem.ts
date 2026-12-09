import type { FundReference, ReferenceGap, StockReference } from "../../api/ceilingTypes";
import type { MarketReferences, PageRefValue } from "../../api/priceReferencesTypes";

/**
 * Os motivos que só a página conhece viram o motivo mais perto da Análise, que
 * é o que a escolha do teto sabe escrever (o papel da carteira tem os mesmos
 * números lá e aqui).
 */
function analysisGap(gap: PageRefValue["gap"]): ReferenceGap | null {
  switch (gap) {
    case null:
      return null;
    case "dividends_pending":
      return "no_dividends";
    case "fundamentals_pending":
    case "unit":
    case "not_for_reit":
    case "foreign_issuer":
    case "share_classes":
      return "no_fundamentals";
    default:
      return gap;
  }
}

const plain = (ref: PageRefValue) => ({ value: ref.value, gap: analysisGap(ref.gap) });

/** As referências da página na forma que a escolha do teto da Análise lê. `null` fora da carteira. */
export function pickerItem(refs: MarketReferences): StockReference | FundReference | null {
  if (!refs.asset_id) return null;
  const base = {
    asset_id: refs.asset_id,
    label: refs.symbol,
    asset_class: refs.family === "fund" ? ("br_reits" as const) : ("br_stocks" as const),
    unit_price: refs.price,
    ceiling: refs.ceiling,
  };
  if (refs.stock) {
    const { bazin, graham, combined } = refs.stock;
    return { ...base, bazin: { ...plain(bazin), annual_average: bazin.annual_average, years: bazin.years }, graham: plain(graham), combined: plain(combined) };
  }
  if (refs.fund) {
    const fund = refs.fund;
    return {
      ...base,
      fund_type: fund.fund_type,
      composition: fund.composition,
      nav: plain(fund.nav),
      fund_yield: { ...plain(fund.fund_yield), dividends_12m: fund.fund_yield.dividends_12m, target: fund.fund_yield.target },
      combined: plain(fund.combined),
      indicators: null,
    };
  }
  return null;
}
