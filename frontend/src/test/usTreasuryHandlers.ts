import { http, HttpResponse, type HttpHandler } from "msw";
import type { AssetTreasury, CreateTreasuryRequest, TreasuryLookup, TreasurySecurity } from "../api/usTreasuryTypes";
import type { StoredAsset } from "./fixtures";
import { getDb, portfolioView } from "./handlers";
import { portfolioOf } from "./scope";

/*
 * O Treasury americano no banco falso (docs/api.md § Treasury americano), com
 * títulos fictícios: uma Note, um Bill e um TIPS. Nenhum dado é de carteira
 * real.
 */

export const NOTE_CUSIP = "91282CZZ7";
export const BILL_CUSIP = "912797ZZ3";
export const TIPS_CUSIP = "91282CYY1";

/** O dólar dos fixtures. */
const DOLLAR = 5.5;

export function sampleSecurity(cusip = NOTE_CUSIP): TreasurySecurity {
  if (cusip === BILL_CUSIP) {
    return {
      cusip,
      kind: "bill",
      name: "Treasury Bill 21/01/2027",
      coupon_rate: 0,
      issue_date: "2026-10-22",
      dated_date: "2026-10-22",
      maturity: "2027-01-21",
      term: "13-Week",
      next_coupon_dates: [],
      ref_cpi_base: null,
    };
  }
  if (cusip === TIPS_CUSIP) {
    return {
      cusip,
      kind: "tips",
      name: "TIPS 2% 15/07/2035",
      coupon_rate: 2,
      issue_date: "2025-07-31",
      dated_date: "2025-07-15",
      maturity: "2035-07-15",
      term: "10-Year",
      next_coupon_dates: ["2027-01-15", "2027-07-15"],
      ref_cpi_base: 300,
    };
  }
  return {
    cusip: NOTE_CUSIP,
    kind: "note",
    name: "Treasury Note 4,5% 15/06/2029",
    coupon_rate: 4.5,
    issue_date: "2024-06-15",
    dated_date: "2024-06-15",
    maturity: "2029-06-15",
    term: "5-Year",
    next_coupon_dates: ["2026-12-15", "2027-06-15", "2027-12-15", "2028-06-15"],
    ref_cpi_base: null,
  };
}

export function sampleLookup(cusip = NOTE_CUSIP): TreasuryLookup {
  const security = sampleSecurity(cusip);
  const tips = security.kind === "tips";
  const bill = security.kind === "bill";
  return {
    security,
    valuation: {
      date: "2026-12-01",
      rate_source: "curve",
      curve: tips ? "real" : "nominal",
      extrapolated: false,
      yield_percent: tips ? 2.85 : bill ? 4.31 : 4.732,
      clean: bill ? 99.03 : tips ? 96.4 : 99.41,
      accrued: bill ? 0 : tips ? 0.75 : 2.054,
      dirty: bill ? 99.03 : tips ? 97.15 : 101.464,
      index_ratio: tips ? 1.0087 : null,
      index_ratio_source: tips ? "official" : null,
      adjusted_clean: tips ? 97.23868 : null,
      adjusted_accrued: tips ? 0.756525 : null,
      value_per_lot: bill ? 99.03 : tips ? 97.995205 : 101.464,
      current_yield: bill ? null : tips ? 2.075 : 4.527,
      modified_duration: bill ? 0.13 : tips ? 7.9 : 2.33,
      discount_rate: bill ? 4.24 : null,
    },
    unavailable_reason: null,
  };
}

export function sampleAssetTreasury(cusip = NOTE_CUSIP, lots = 50): AssetTreasury {
  const lookup = sampleLookup(cusip);
  const perLot = lookup.valuation?.value_per_lot ?? 0;
  const half = lookup.security.coupon_rate / 2;
  const valueUsd = Math.round(perLot * lots * 100) / 100;
  return {
    ...lookup,
    position: {
      lots,
      face_value: lots * 100,
      value_usd: valueUsd,
      fx_rate: DOLLAR,
      value_brl: Math.round(valueUsd * DOLLAR * 100) / 100,
      maturity_principal_usd: lookup.security.kind === "tips" ? lots * 100 * 1.0087 : lots * 100,
    },
    coupons: lookup.security.next_coupon_dates.slice(0, 2).map((pay_date) => ({
      pay_date,
      per_lot_usd: half,
      total_usd: half * lots,
      total_brl: half * lots * DOLLAR,
      withholding_rate: 0,
    })),
  };
}

/** Um Treasury na carteira falsa: a Note fictícia, 50 lotes (US$ 5.000 de face). */
export function treasuryAsset(id = "ust-note"): StoredAsset {
  const lookup = sampleLookup(NOTE_CUSIP);
  return {
    id,
    asset_class: "intl_fixed_income",
    symbol: NOTE_CUSIP,
    display_name: lookup.security.name,
    quantity: 50,
    quote_price: Math.round((lookup.valuation?.value_per_lot ?? 0) * DOLLAR * 100) / 100,
    manual_price: null,
    currency: "USD",
    score_override: 7,
    answers: {},
    listed_on_b3: false,
    treasury: true,
    quote_at: "2026-12-01T03:00:00Z",
    cost_basis: 26_500,
  };
}

const KNOWN = new Set([NOTE_CUSIP, BILL_CUSIP, TIPS_CUSIP]);

const problem = (status: number, detail: string) =>
  HttpResponse.json(
    { type: "urn:prumo:error:validation_failed", title: "Dados invalidos", status, code: "validation_failed", detail },
    { status, headers: { "Content-Type": "application/problem+json" } },
  );

export const usTreasuryHandlers: HttpHandler[] = [
  http.get("/api/v1/us-treasuries/:cusip", ({ params }) => {
    const cusip = String(params.cusip).toUpperCase();
    if (!KNOWN.has(cusip)) return problem(422, `O Tesouro americano nao tem titulo com o CUSIP ${cusip}.`);
    return HttpResponse.json(sampleLookup(cusip));
  }),
  http.get("/api/v1/assets/:id/us-treasury", ({ request, params }) => {
    const asset = getDb(portfolioOf(request)).assets.find((a) => a.id === params.id && a.treasury);
    if (!asset?.symbol) return problem(404, "O recurso pedido nao existe.");
    return HttpResponse.json(sampleAssetTreasury(asset.symbol, asset.quantity));
  }),
  http.post("/api/v1/us-treasuries", async ({ request }) => {
    const body = (await request.json()) as CreateTreasuryRequest;
    const cusip = body.cusip.toUpperCase();
    if (!KNOWN.has(cusip)) return problem(422, `O Tesouro americano nao tem titulo com o CUSIP ${cusip}.`);
    const pid = portfolioOf(request);
    const db = getDb(pid);
    const lookup = sampleLookup(cusip);
    const lots = (body.face_value ?? 0) / 100;
    const stored: StoredAsset = {
      id: `ust-${db.nextId++}`,
      asset_class: "intl_fixed_income",
      symbol: cusip,
      display_name: lookup.security.name,
      quantity: lots,
      quote_price: Math.round((lookup.valuation?.value_per_lot ?? 0) * DOLLAR * 100) / 100,
      manual_price: null,
      currency: "USD",
      score_override: body.score_override ?? null,
      answers: {},
      listed_on_b3: false,
      treasury: true,
      quote_at: "2026-12-01T03:00:00Z",
      cost_basis: body.purchase_price && lots > 0 ? lots * body.purchase_price * (body.fx_rate ?? DOLLAR) : null,
    };
    db.assets.push(stored);
    return HttpResponse.json(portfolioView(pid).assets.find((a) => a.id === stored.id), { status: 201 });
  }),
];
