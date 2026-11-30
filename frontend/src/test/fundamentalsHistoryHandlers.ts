import { http, HttpResponse } from "msw";
import type {
  CompanyHistory,
  CompanyYear,
  FundamentalsHistory,
  FundHistory,
  FundYear,
  HoldingDiscount,
  HoldingView,
} from "../api/fundamentalsHistoryTypes";
import type { Figure } from "../api/fundamentalsTypes";

/*
 * O servidor falso do histórico ano a ano e do desconto de holding
 * (`GET /fundamentals/history`, `GET /fundamentals/holding`). Tudo FICTÍCIO:
 * companhias, fundos e números inventados.
 */

const known = (value: number): Figure => ({ value, gap: null });
const missing = (gap: Figure["gap"]): Figure => ({ value: null, gap });

let histories: Record<string, FundamentalsHistory> = {};
let holdings: Record<string, HoldingView> = {};

export function setFundamentalsHistory(symbol: string, history: FundamentalsHistory) {
  histories[symbol] = history;
}

export function setHoldingView(symbol: string, view: HoldingView) {
  holdings[symbol] = view;
}

export function resetFundamentalsHistory() {
  histories = {};
  holdings = {};
}

/** Sem histórico guardado: a companhia ainda sem ano fechado (o texto não repete o dos fundamentos). */
function emptyHistory(symbol: string, assetClass: string): FundamentalsHistory {
  if (assetClass === "br_reits") {
    return { symbol, kind: "fund", company: null, fund: { cnpj: "00.000.000/0001-91", name: "FUNDO FICTICIO", years: [] }, reason: null };
  }
  return { symbol, kind: "company", company: { ...sampleCompanyHistory(), years: [] }, fund: null, reason: null };
}

export const fundamentalsHistoryHandlers = [
  http.get("/api/v1/fundamentals/history", ({ request }) => {
    const url = new URL(request.url);
    const symbol = url.searchParams.get("symbol") ?? "";
    const assetClass = url.searchParams.get("class") ?? "br_stocks";
    return HttpResponse.json(histories[symbol] ?? emptyHistory(symbol, assetClass));
  }),
  http.get("/api/v1/fundamentals/holding", ({ request }) => {
    const symbol = new URL(request.url).searchParams.get("symbol") ?? "";
    const view: HoldingView = holdings[symbol] ?? { symbol, kind: "not_holding", holding: null, reason: null };
    return HttpResponse.json(view);
  }),
];

/** Um exercício fictício de uma indústria que cresce 10% ao ano a partir de 2016. */
export function sampleCompanyYear(year: number, overrides: Partial<NonNullable<CompanyYear["figures"]>> = {}): CompanyYear {
  const growth = 1.1 ** (year - 2016);
  return {
    year,
    figures: {
      period_start: `${year}-01-01`,
      period_end: `${year}-12-31`,
      source: { kind: "annual", reference_date: `${year}-12-31`, version: 1, scope: "consolidated", column: "current" },
      template: "commercial",
      revenue: known(Math.round(1_000_000_000 * growth)),
      net_income: known(Math.round(120_000_000 * growth)),
      gross_margin: known(0.32),
      ebit_margin: known(0.16),
      net_margin: known(0.12),
      roe: known(0.18),
      roic: known(0.14),
      net_debt_to_ebitda: known(1.2),
      payout: known(0.5),
      price_date: `${year}-12-29`,
      price: known(Number((20 * growth).toFixed(2))),
      shares: known(100_000_000),
      market_cap: known(Math.round(2_000_000_000 * growth)),
      price_to_earnings: known(16.7),
      price_to_book: known(2.4),
      dividend_yield: known(0.03),
      ev_to_ebit: known(13.5),
      ...overrides,
    },
  };
}

export function sampleCompanyHistory(years: CompanyYear[] = [2021, 2022, 2023, 2024, 2025].map((y) => sampleCompanyYear(y))): CompanyHistory {
  return {
    cvm_code: 99901,
    name: "INDUSTRIA FICTICIA S.A.",
    template: "commercial",
    holding: false,
    shares_basis: "current_adjusted_by_splits",
    current_shares: 100_000_000,
    years,
  };
}

export function sampleFundYear(year: number, overrides: Partial<FundYear> = {}): FundYear {
  return {
    year,
    nav_reference_date: `${year}-12-01`,
    nav_per_share: known(100 + (year - 2018)),
    price_date: `${year}-12-29`,
    price: known(95 + (year - 2018) * 2),
    price_to_book: known(0.95),
    dividends_per_share: known(Number((8 + (year - 2018) * 0.3).toFixed(2))),
    dividend_yield: known(0.085),
    vacancy_reference_date: `${year}-12-31`,
    vacancy: known(0.06),
    ...overrides,
  };
}

export function sampleFundHistory(years: FundYear[] = [2021, 2022, 2023, 2024, 2025].map((y) => sampleFundYear(y))): FundHistory {
  return { cnpj: "00.000.000/0001-91", name: "FUNDO FICTICIO FII", years };
}

/** Uma holding fictícia com um banco e uma indústria listados e duas fechadas. */
export function sampleHoldingDiscount(overrides: Partial<HoldingDiscount> = {}): HoldingDiscount {
  return {
    name: "HOLDING FICTICIA S.A.",
    stakes_reference: "2026-12-31",
    holding_value: 80_000_000_000,
    stakes_value: 100_000_000_000,
    discount: 0.2,
    gap: null,
    counted: [
      {
        investee_cnpj: "22222222000122",
        name: "BANCO FICTICIO S.A.",
        declared_percent: 37.5,
        counted_percent: 37.49,
        common: 4_000_000_000,
        preferred: 200_000,
        common_ticker: "BFIC3",
        common_price: 22.5,
        preferred_ticker: "BFIC4",
        preferred_price: 25,
        value: 90_000_000_000,
        weight: 0.9,
        via: ["INTERMEDIARIA FICTICIA S.A."],
        changed_on: "2026-05-19",
      },
      {
        investee_cnpj: "33333333000133",
        name: "INDUSTRIA FICTICIA S.A.",
        declared_percent: 30,
        counted_percent: 30.2,
        common: 150_000_000,
        preferred: 0,
        common_ticker: "IFIC3",
        common_price: 66.67,
        preferred_ticker: null,
        preferred_price: null,
        value: 10_000_000_000,
        weight: 0.1,
        via: [],
        changed_on: "2026-01-05",
      },
    ],
    outside: [
      { investee_cnpj: "44444444000144", name: "SANEAMENTO FICTICIO S.A.", declared_percent: 13.27, issue: "not_listed" },
      { investee_cnpj: "55555555000155", name: "MINERADORA FICTICIA S.A.", declared_percent: 3.6, issue: "quantity_not_declared" },
    ],
    ...overrides,
  };
}

export { known as knownFigure, missing as missingFigure };
