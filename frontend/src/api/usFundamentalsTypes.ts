import type { AssetClass } from "./types";
import type { Figure, FundamentalsGap, UnsupportedReason } from "./fundamentalsTypes";

/**
 * Fundamentos dos EUA pela SEC (docs/api.md § Fundamentos dos EUA). Valor em
 * dinheiro vem na moeda do balanço (`currency`, quase sempre `USD`); o valor de
 * mercado também em reais. Toda medida é `{ value, gap }`.
 */

/** O FFO de um REIT pela definição da Nareit e as partes da conta. */
export type UsFfo = {
  net_income: Figure;
  depreciation: Figure;
  impairment: number;
  impairment_reported: boolean;
  gains: number;
  gains_reported: boolean;
  value: Figure;
  per_share: Figure;
  dividends_to_ffo: Figure;
  /** Sempre sem número (`not_computable`). */
  affo: Figure;
  /** O FFO que a empresa declara numa extensão própria do XBRL, quando há. */
  reported: number | null;
};

export type UsPeriod = {
  period_start: string;
  period_end: string;
  operating_cash_flow: Figure;
  capex: Figure;
  free_cash_flow: Figure;
  dividends_paid: Figure;
  buybacks: Figure;
  stock_issued: number;
  stock_issued_reported: boolean;
  net_buyback: Figure;
  diluted_eps: Figure;
  diluted_shares: Figure;
  ffo: UsFfo | null;
};

export type UsMarket = {
  price: number | null;
  price_currency: string | null;
  market_cap: Figure;
  market_cap_brl: Figure;
  price_to_earnings: Figure;
  price_to_book: Figure;
  ev_to_ebit: Figure;
  dividend_yield: Figure;
  shareholder_yield: Figure;
  buyback_yield: Figure;
  fcf_yield: Figure;
  price_to_ffo: Figure;
};

export type Fx = { rate: number; as_of: string };

export type UsFundamentals = {
  cik: number;
  currency: string;
  reit: boolean;
  sic: string | null;
  sic_description: string | null;
  annual_form: string | null;
  foreign: boolean;
  latest: { form: string; period_end: string; filed: string } | null;
  synced_at: string | null;
  stale: boolean;
  disabled_reason: string | null;
  shares: {
    reported: number | null;
    reported_on: string | null;
    source: string | null;
    current: number | null;
    other_classes: string[];
    gap: FundamentalsGap | null;
  };
  trailing: UsPeriod | null;
  /** O LPA diluído do último exercício, como a empresa reporta. */
  annual_diluted_eps: Figure;
  market: UsMarket;
  usd_brl: Fx | null;
  properties: { count: number; as_of: string } | null;
};

/** `GET /market/us/{symbol}`: o cabeçalho da página de um papel dos EUA. */
export type UsAsset = {
  symbol: string;
  name: string | null;
  class: AssetClass;
  sic_description: string | null;
  reason: UnsupportedReason | null;
  asset_id: string | null;
  now: {
    price: number;
    currency: string;
    as_of: string;
    previous_close: number | null;
    previous_date: string | null;
    day_change: number | null;
  } | null;
  usd_brl: Fx | null;
};
