import { http, HttpResponse } from "msw";
import type { AssetFundamentals, Figure } from "../api/fundamentalsTypes";
import type { FundamentalsHistory } from "../api/fundamentalsHistoryTypes";
import type { UsAsset, UsFundamentals } from "../api/usFundamentalsTypes";
import { samplePeriod } from "./fundamentalsHandlers";

/**
 * Os fundamentos dos EUA no servidor falso (docs/api.md § Fundamentos dos
 * EUA): uma empresa e um REIT fictícios (XMPL e XREIT), números redondos.
 */

const known = (value: number): Figure => ({ value, gap: null });
const NIL = "00000000-0000-0000-0000-000000000000";

export function sampleUs(overrides: Partial<UsFundamentals> = {}): UsFundamentals {
  return {
    cik: 1,
    currency: "USD",
    reit: false,
    sic: "3571",
    sic_description: "Electronic Computers",
    annual_form: "10-K",
    foreign: false,
    latest: { form: "10-Q", period_end: "2026-09-26", filed: "2026-10-30" },
    synced_at: "2026-12-01T15:00:00Z",
    stale: false,
    disabled_reason: null,
    shares: { reported: 1_000_000_000, reported_on: "2026-10-20", source: "dei:EntityCommonStockSharesOutstanding", current: 1_000_000_000, other_classes: [], gap: null },
    trailing: {
      period_start: "2025-09-28",
      period_end: "2026-09-26",
      operating_cash_flow: known(30_000_000_000),
      capex: known(5_000_000_000),
      free_cash_flow: known(25_000_000_000),
      dividends_paid: known(4_000_000_000),
      buybacks: known(12_000_000_000),
      stock_issued: 2_000_000_000,
      stock_issued_reported: true,
      net_buyback: known(10_000_000_000),
      diluted_eps: { value: null, gap: "not_reported" },
      diluted_shares: known(1_010_000_000),
      ffo: null,
    },
    annual_diluted_eps: known(19.8),
    market: {
      price: 400,
      price_currency: "USD",
      market_cap: known(400_000_000_000),
      market_cap_brl: known(2_200_000_000_000),
      price_to_earnings: known(20),
      price_to_book: known(8),
      ev_to_ebit: known(16.5),
      dividend_yield: known(0.01),
      shareholder_yield: known(0.035),
      buyback_yield: known(0.025),
      fcf_yield: known(0.0625),
      price_to_ffo: { value: null, gap: "not_reported" },
    },
    usd_brl: { rate: 5.5, as_of: "2026-12-01T20:00:00Z" },
    properties: null,
    ...overrides,
  };
}

export function sampleUsReit(): UsFundamentals {
  const base = sampleUs();
  return sampleUs({
    cik: 2,
    reit: true,
    sic: "6798",
    sic_description: "Real Estate Investment Trusts",
    trailing: base.trailing && {
      ...base.trailing,
      free_cash_flow: known(900_000_000),
      net_buyback: known(0),
      stock_issued_reported: false,
      ffo: {
        net_income: known(1_000_000_000),
        depreciation: known(2_500_000_000),
        impairment: 300_000_000,
        impairment_reported: true,
        gains: 200_000_000,
        gains_reported: true,
        value: known(3_600_000_000),
        per_share: known(4),
        dividends_to_ffo: known(0.75),
        affo: { value: null, gap: "not_computable" },
        reported: null,
      },
    },
    market: { ...base.market, price: 54, market_cap: known(54_000_000_000), market_cap_brl: known(297_000_000_000), price_to_earnings: known(54), price_to_ffo: known(15) },
    properties: { count: 1500, as_of: "2025-12-31" },
  });
}

/** Uma empresa dos EUA no formato dos fundamentos (company + us). */
export function usCompanyEntry(symbol: string, us: UsFundamentals, assetId = NIL): AssetFundamentals {
  return {
    asset_id: assetId,
    symbol,
    kind: "company",
    fund: null,
    reason: null,
    us,
    company: {
      cvm_code: null,
      name: us.reit ? "EXEMPLO IMOVEIS TRUST" : "EXEMPLO CORP",
      template: "commercial",
      holding: false,
      judicial_recovery: null,
      issuer_status: null,
      registration_status: null,
      latest_filing: { kind: "quarterly", reference_date: "2026-09-26", version: 0, scope: "consolidated", column: "current" },
      synced_at: "2026-12-01T15:00:00Z",
      trailing: samplePeriod({ period_start: "2025-09-28", period_end: "2026-09-26" }),
      years: [2021, 2022, 2023, 2024, 2025].map((year) => ({ year, figures: samplePeriod({ period_end: `${year}-09-27` }) })),
      profitable_years: { positive: 5, known: 5, window: 5, gap: null },
      positive_operating_cash_years: { positive: 5, known: 5, window: 5, gap: null },
      revenue_cagr: known(0.08),
      earnings_cagr: known(0.1),
      shares: us.shares.current,
      earnings_per_share: known(20),
      book_value_per_share: known(50),
    },
  };
}

/** O histórico ano a ano de uma empresa dos EUA. */
export function usHistory(symbol: string, reit: boolean): FundamentalsHistory {
  const year = (y: number, k: number) => ({
    year: y,
    figures: {
      period_start: `${y - 1}-09-28`,
      period_end: `${y}-09-27`,
      source: { kind: "annual" as const, reference_date: `${y}-09-27`, version: 0, scope: "consolidated" as const, column: "current" as const },
      template: "commercial" as const,
      revenue: known(100_000_000_000 * k),
      net_income: known(20_000_000_000 * k),
      gross_margin: known(0.4),
      ebit_margin: known(0.3),
      net_margin: known(0.2),
      roe: known(0.3),
      roic: known(0.25),
      net_debt_to_ebitda: known(0.5),
      payout: known(0.2),
      price_date: `${y}-09-26`,
      price: known(100 * k),
      shares: known(1_000_000_000),
      market_cap: known(100_000_000_000 * k),
      price_to_earnings: known(5),
      price_to_book: known(3),
      dividend_yield: known(0.01),
      ev_to_ebit: known(4),
    },
    us: {
      free_cash_flow: known(15_000_000_000 * k),
      net_buyback: known(8_000_000_000),
      dividends_paid: known(3_000_000_000),
      diluted_eps: known(20 * k),
      ffo: reit ? known(3_000_000_000 * k) : { value: null, gap: "not_reported" as const },
      ffo_per_share: reit ? known(3 * k) : { value: null, gap: "not_reported" as const },
      dividends_to_ffo: reit ? known(0.8) : { value: null, gap: "not_reported" as const },
      price_to_ffo: reit ? known(14) : { value: null, gap: "not_reported" as const },
    },
  });
  return {
    symbol,
    kind: "company",
    fund: null,
    reason: null,
    company: {
      cvm_code: null,
      currency: "USD",
      reit,
      name: reit ? "EXEMPLO IMOVEIS TRUST" : "EXEMPLO CORP",
      template: "commercial",
      holding: false,
      shares_basis: "cover_of_each_year",
      current_shares: 1_000_000_000,
      years: [2022, 2023, 2024, 2025].map((y, i) => year(y, 1 + i * 0.1)),
    },
  };
}

/** O cabeçalho da página de um papel dos EUA. */
export function usAsset(symbol: string, overrides: Partial<UsAsset> = {}): UsAsset {
  const reit = symbol === "XREIT";
  return {
    symbol,
    name: reit ? "Exemplo Imoveis Trust" : "Exemplo Corp",
    class: reit ? "us_reits" : "intl_stocks",
    sic_description: reit ? "Real Estate Investment Trusts" : "Electronic Computers",
    reason: null,
    asset_id: null,
    now: { price: reit ? 54 : 400, currency: "USD", as_of: "2026-12-01T20:00:00Z", previous_close: reit ? 53 : 395, previous_date: "2026-11-30", day_change: reit ? 0.018868 : 0.012658 },
    usd_brl: { rate: 5.5, as_of: "2026-12-01T20:00:00Z" },
    ...overrides,
  };
}

/** `GET /market/us/:symbol`: XMPL e XREIT; o resto, 404. */
export const usFundamentalsHandlers = [
  http.get("/api/v1/market/us/:symbol", ({ params }) => {
    const symbol = String(params.symbol).toUpperCase();
    if (symbol !== "XMPL" && symbol !== "XREIT") {
      return HttpResponse.json({ title: "Nao encontrado", status: 404 }, { status: 404 });
    }
    return HttpResponse.json(usAsset(symbol));
  }),
];
