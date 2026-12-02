import type { AccountTemplate, Figure, FilingRef, UnsupportedReason } from "./fundamentalsTypes";

/**
 * `GET /api/v1/fundamentals/history` e `GET /api/v1/fundamentals/holding`
 * (docs/api.md § Fundamentos ano a ano, § Desconto de holding). Por símbolo,
 * não por ativo da carteira. Toda medida é `{ value, gap }`; razões em fração
 * (0,15 = 15%), múltiplos em vezes, valores em reais.
 */

export type CompanyYearFigures = {
  period_start: string;
  period_end: string;
  source: FilingRef;
  template: AccountTemplate;
  revenue: Figure;
  /** Lucro dos controladores. */
  net_income: Figure;
  gross_margin: Figure;
  ebit_margin: Figure;
  net_margin: Figure;
  roe: Figure;
  roic: Figure;
  net_debt_to_ebitda: Figure;
  /** Juros sobre capital próprio + dividendos (DVA) sobre o lucro. */
  payout: Figure;
  /** O pregão do fechamento usado nos indicadores de mercado. */
  price_date: string | null;
  price: Figure;
  shares: Figure;
  market_cap: Figure;
  price_to_earnings: Figure;
  price_to_book: Figure;
  dividend_yield: Figure;
  ev_to_ebit: Figure;
};

/** EUA: o que só a SEC dá de um exercício (docs/fundamentos.md, seção EUA). */
export type UsYear = {
  free_cash_flow: Figure;
  net_buyback: Figure;
  dividends_paid: Figure;
  diluted_eps: Figure;
  ffo: Figure;
  ffo_per_share: Figure;
  dividends_to_ffo: Figure;
  price_to_ffo: Figure;
};

export type CompanyYear = { year: number; figures: CompanyYearFigures | null; us?: UsYear | null };

export type CompanyHistory = {
  /** `null` numa empresa dos EUA. */
  cvm_code: number | null;
  /** A moeda dos valores: `BRL` (CVM) ou a do balanço da SEC (`USD`). */
  currency?: string;
  /** REIT dos EUA: o FFO é o número principal. */
  reit?: boolean;
  name: string;
  template: AccountTemplate;
  holding: boolean;
  /** As ações de cada ano: as de hoje (B3), desfeitos os desdobramentos depois da data. */
  shares_basis: "current_adjusted_by_splits" | "cover_of_each_year";
  current_shares: number | null;
  years: CompanyYear[];
};

export type FundYear = {
  year: number;
  nav_reference_date: string | null;
  nav_per_share: Figure;
  price_date: string | null;
  price: Figure;
  price_to_book: Figure;
  /** Proventos por cota com data ex no ano. */
  dividends_per_share: Figure;
  dividend_yield: Figure;
  vacancy_reference_date: string | null;
  vacancy: Figure;
};

export type FundHistory = { cnpj: string; name: string; years: FundYear[] };

export type FundamentalsHistory =
  | { symbol: string; kind: "company"; company: CompanyHistory; fund: null; reason: null }
  | { symbol: string; kind: "fund"; company: null; fund: FundHistory; reason: null }
  | { symbol: string; kind: "unsupported"; company: null; fund: null; reason: UnsupportedReason };

/** Por que uma participação fica fora da conta do desconto. */
export type StakeIssue =
  | "not_listed"
  | "quantity_not_declared"
  | "position_mismatch"
  | "position_unverified"
  | "class_not_traded"
  | "no_quote";

/** Por que o desconto não sai. */
export type DiscountGap = "no_listed_stakes" | "incomplete_stakes" | "no_holding_value";

export type CountedStake = {
  investee_cnpj: string;
  name: string;
  declared_percent: number | null;
  /** A participação contada pela posição acionária, de 0 a 100. */
  counted_percent: number;
  common: number;
  preferred: number;
  common_ticker: string | null;
  preferred_ticker: string | null;
  common_price: number | null;
  preferred_price: number | null;
  value: number;
  /** A parte no valor das participações contadas, de 0 a 1. */
  weight: number;
  via: string[];
  changed_on: string | null;
};

export type OutsideStake = {
  investee_cnpj: string;
  name: string;
  declared_percent: number | null;
  issue: StakeIssue;
};

export type HoldingDiscount = {
  name: string;
  stakes_reference: string | null;
  holding_value: number | null;
  stakes_value: number | null;
  /** `1 − holding ÷ participações`, em fração; `null` com `gap`. */
  discount: number | null;
  gap: DiscountGap | null;
  counted: CountedStake[];
  outside: OutsideStake[];
};

export type HoldingView =
  | { symbol: string; kind: "holding"; holding: HoldingDiscount; reason: null }
  | { symbol: string; kind: "not_holding"; holding: null; reason: null }
  | { symbol: string; kind: "unsupported"; holding: null; reason: UnsupportedReason };
