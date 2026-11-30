import { http, HttpResponse, type HttpHandler } from "msw";
import type { CompanyYear, FundamentalsHistory, FundYear, HoldingView } from "../api/fundamentalsHistoryTypes";
import type { Figure } from "../api/fundamentalsTypes";
import {
  sampleCompanyHistory,
  sampleCompanyYear,
  sampleFundHistory,
  sampleFundYear,
  sampleHoldingDiscount,
} from "../test/fundamentalsHistoryHandlers";

/*
 * O histórico ano a ano e o desconto de holding no modo de demonstração:
 * dezesseis exercícios de uma companhia (2010 a 2025, com um prejuízo, um ano
 * sem balanço e o ROIC sem taxa de IR num ano) e dez anos de um FII, para
 * medir a tabela cheia e o gráfico. Tudo FICTÍCIO.
 */

const known = (value: number): Figure => ({ value, gap: null });
const gap = (reason: Figure["gap"]): Figure => ({ value: null, gap: reason });
const HOLDING = gap("holding");

function companyYears(holding: boolean): CompanyYear[] {
  return Array.from({ length: 16 }, (_, i) => 2010 + i).map((year) => {
    if (year === 2013) return { year, figures: null };
    const wave = Math.sin(year) * 0.03;
    const loss = year === 2015;
    const base = sampleCompanyYear(year, {
      net_income: known(loss ? -45_000_000 : Math.round(120_000_000 * 1.08 ** (year - 2010))),
      net_margin: loss ? known(-0.05) : known(0.12 + wave),
      gross_margin: known(0.31 + wave),
      ebit_margin: known(0.15 + wave),
      roe: known(loss ? -0.04 : 0.16 + wave),
      roic: year === 2016 ? gap("tax_rate_undefined") : known(0.13 + wave),
      payout: loss ? gap("non_positive_base") : known(0.45 + wave),
      price_to_earnings: loss ? gap("non_positive_base") : known(14 + wave * 40),
      dividend_yield: year < 2016 ? gap("insufficient_history") : known(0.031 + wave / 3),
    });
    if (!holding || !base.figures) return base;
    return {
      year,
      figures: {
        ...base.figures,
        gross_margin: HOLDING,
        ebit_margin: HOLDING,
        net_margin: HOLDING,
        roic: HOLDING,
        net_debt_to_ebitda: HOLDING,
        ev_to_ebit: HOLDING,
      },
    };
  });
}

function fundYears(): FundYear[] {
  return Array.from({ length: 10 }, (_, i) => 2016 + i).map((year) =>
    sampleFundYear(year, {
      nav_per_share: year === 2016 ? gap("no_filing") : known(98 + (year - 2016) * 1.5),
      price_to_book: year === 2016 ? gap("no_filing") : known(0.88 + Math.sin(year) * 0.08),
      dividend_yield: known(0.078 + Math.cos(year) * 0.008),
      vacancy: year === 2017 ? gap("no_quarterly_report") : known(0.04 + Math.abs(Math.sin(year)) * 0.05),
    }),
  );
}

function demoHistory(symbol: string, assetClass: string): FundamentalsHistory {
  if (assetClass === "br_reits") {
    return { symbol, kind: "fund", company: null, fund: sampleFundHistory(fundYears()), reason: null };
  }
  const holding = symbol === "ITSA4";
  return {
    symbol,
    kind: "company",
    company: { ...sampleCompanyHistory(companyYears(holding)), holding, name: holding ? "HOLDING FICTICIA S.A." : "INDUSTRIA FICTICIA S.A." },
    fund: null,
    reason: null,
  };
}

function demoHolding(symbol: string): HoldingView {
  if (symbol !== "ITSA4") return { symbol, kind: "not_holding", holding: null, reason: null };
  return { symbol, kind: "holding", holding: sampleHoldingDiscount(), reason: null };
}

export const demoFundamentalsHistoryHandlers: HttpHandler[] = [
  http.get("/api/v1/fundamentals/history", ({ request }) => {
    const url = new URL(request.url);
    return HttpResponse.json(demoHistory(url.searchParams.get("symbol") ?? "", url.searchParams.get("class") ?? "br_stocks"));
  }),
  http.get("/api/v1/fundamentals/holding", ({ request }) =>
    HttpResponse.json(demoHolding(new URL(request.url).searchParams.get("symbol") ?? "")),
  ),
];
