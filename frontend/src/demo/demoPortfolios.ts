import { ALL_PORTFOLIOS } from "../api/scope";
import type { LivePrices } from "../api/types";
import { defaultGoals, TREASURY_AT, type StoredAsset } from "../test/fixtures";
import { allPortfolio, getDb, portfolioView, seedDb } from "../test/handlers";
import {
  firstPortfolio,
  FIRST_PORTFOLIO_ID,
  resetScopeState,
  secondPortfolio,
  SECOND_PORTFOLIO_ID,
  SELF_TAXPAYER_ID,
} from "../test/scope";
import { datePortfolio } from "./demoHome";

/*
 * As carteiras da demonstração, FICTÍCIAS: "Aposentadoria" (a carteira 1, com
 * os ativos dos testes) e "Reserva" (renda fixa, Tesouro Selic e um pouco de
 * KNRI11 — o mesmo FII das duas, para "Todas" mostrar a quebra por carteira).
 * Com duas, o seletor aparece no alto da navegação.
 */

function reserveAssets(): StoredAsset[] {
  return [
    {
      id: "r-selic",
      asset_class: "fixed_income",
      symbol: "TD-SELIC-20290301",
      display_name: "Tesouro Selic 2029",
      quantity: 1.5,
      quote_price: 20305.65,
      manual_price: null,
      currency: "BRL",
      score_override: 8,
      answers: {},
      treasury: true,
      quote_at: TREASURY_AT,
      cost_basis: 29000,
    },
    {
      id: "r-cdb",
      asset_class: "fixed_income",
      symbol: null,
      display_name: "CDB Liquidez Diária Fictício",
      quantity: 8000,
      quote_price: 1,
      manual_price: 1,
      currency: "BRL",
      score_override: 7,
      answers: {},
      cost_basis: 7600,
    },
    {
      id: "r-knri",
      asset_class: "br_reits",
      symbol: "KNRI11",
      display_name: "Kinea Renda Imobiliária",
      quantity: 6,
      quote_price: 142,
      manual_price: null,
      currency: "BRL",
      score_override: null,
      answers: {},
      sector: "Tijolo",
      segment: "Multicategoria",
      cost_basis: 810,
    },
  ];
}

/** Liga as duas carteiras fictícias no banco falso da demonstração. */
export function seedDemoPortfolios(): void {
  resetScopeState({
    portfolios: [firstPortfolio("Aposentadoria"), secondPortfolio("Reserva")],
    taxpayers: [{ id: SELF_TAXPAYER_ID, name: "Eu", is_self: true }],
    institutions: [
      { institution: "corretora exemplo s/a", portfolio_id: FIRST_PORTFOLIO_ID },
      { institution: "banco ficticio investimentos", portfolio_id: SECOND_PORTFOLIO_ID },
    ],
  });
  const goals = { ...defaultGoals(), fixed_income: 90, br_reits: 10, br_stocks: 0, intl_stocks: 0, us_reits: 0, crypto: 0, intl_fixed_income: 0 };
  seedDb(SECOND_PORTFOLIO_ID, { assets: reserveAssets(), goals });
  // Ids distintos dos da carteira 1 nas posições novas (o contador mora nela).
  getDb().nextId = Math.max(getDb().nextId, 100);
}

/** O evento `prices` da carteira do stream (`/api/v1/portfolios/{pid}/portfolio/stream`). */
export function demoPrices(url: string): LivePrices {
  const pid = /\/portfolios\/([^/]+)\//.exec(url)?.[1] ?? FIRST_PORTFOLIO_ID;
  // O stream pode falar antes da primeira resposta da carteira: os preços são do mesmo dia.
  datePortfolio();
  return pid === ALL_PORTFOLIOS ? allPortfolio() : portfolioView(decodeURIComponent(pid));
}
