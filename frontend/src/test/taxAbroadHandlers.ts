import { http, HttpResponse } from "msw";
import type { TaxAbroad } from "../api/taxAbroadTypes";
import { SELF_TAXPAYER_ID } from "./scope";

/** Os anos da Lei 14.754/2023 que o servidor cobre. */
export const ABROAD_YEARS = [2024, 2025, 2026];

const RULES: TaxAbroad["rules"] = {
  rate: 0.15,
  rate_source: "Lei 14.754/2023, art. 2º, § 1º; IN RFB 2.180/2024, art. 10",
  items: [
    {
      text: "Na declaração anual, separado dos demais rendimentos, pelo regime de caixa; sem isenção de pequeno valor",
      source: "Lei 14.754/2023, arts. 2º e 3º, § 2º; IN RFB 2.180/2024, art. 10, parágrafo único; P&R 640 e 641",
    },
    {
      text: "Perda compensa com rendimentos do exterior do mesmo ano e, o que sobrar, dos anos seguintes, uma vez só, sem correção",
      source: "Lei 14.754/2023, art. 9º; IN RFB 2.180/2024, art. 11; P&R 476",
    },
    {
      text: "PTAX de fechamento de venda do dia do fato gerador (compra, venda, recebimento)",
      source: "Lei 14.754/2023, art. 15; IN RFB 2.180/2024, art. 57; P&R 171 e 474",
    },
  ],
};

const EMPTY_SUMMARY: TaxAbroad["summary"] = {
  gains: 0,
  losses: 0,
  income: 0,
  carried_in: 0,
  base: 0,
  rate: 0.15,
  tax_before_credit: 0,
  foreign_tax_paid: 0,
  credit: 0,
  tax_due: 0,
  carried_out: 0,
};

/**
 * O exterior de uma carteira fictícia (nenhum dado real): em 2025, uma venda
 * com ganho, um dividendo com 30% retidos (pago num sábado: PTAX de sexta),
 * a distribuição de um REIT e o juro de um Treasury; em 2026, uma perda que
 * come parte do dividendo, e a dedução fica pendente (ir.md § 5.20).
 */
export function sampleAbroad(year: number): TaxAbroad {
  const base: TaxAbroad = {
    taxpayer: { id: SELF_TAXPAYER_ID, name: "Eu", is_self: true },
    year,
    covered_years: ABROAD_YEARS,
    since_year: 2024,
    rules: RULES,
    summary: EMPTY_SUMMARY,
    realizations: [],
    incomes: [],
    assets: [],
    skipped: [],
    notices: [],
    doubts: [],
    ptax_through: "2026-12-01",
  };
  if (year === 2025) {
    return {
      ...base,
      summary: {
        gains: 1600,
        losses: 0,
        income: 935,
        carried_in: 0,
        base: 2535,
        rate: 0.15,
        tax_before_credit: 380.25,
        foreign_tax_paid: 195,
        credit: 97.5,
        tax_due: 282.75,
        carried_out: 0,
      },
      realizations: [
        {
          symbol: "XMPL",
          date: "2025-09-15",
          kind: "sale",
          quantity: 10,
          foreign_proceeds: 1200,
          currency: "USD",
          ptax: { day: "2025-09-15", buy: 5.499, sell: 5.5 },
          proceeds: 6600,
          cost: 5000,
          result: 1600,
        },
      ],
      incomes: [
        {
          symbol: "XMPL",
          name: "Exemplo Corp",
          income: "stock_dividend",
          pay_date: "2025-06-14",
          gross: 540,
          foreign_tax: 162,
          credit_limit: 81,
          ptax: { day: "2025-06-13", buy: 5.399, sell: 5.4 },
        },
        {
          symbol: "RLTY",
          name: "Realty Exemplo Trust",
          income: "reit_distribution",
          pay_date: "2025-11-14",
          gross: 110,
          foreign_tax: 33,
          credit_limit: 16.5,
          ptax: { day: "2025-11-14", buy: 5.299, sell: 5.3 },
        },
        {
          symbol: "TNOTE30",
          name: "US Treasury Note 2030",
          income: "treasury_interest",
          pay_date: "2025-11-17",
          gross: 285,
          foreign_tax: 0,
          credit_limit: 42.75,
          ptax: { day: "2025-11-17", buy: 5.299, sell: 5.3 },
        },
      ],
      assets: [
        {
          symbol: "RLTY",
          name: "Realty Exemplo Trust",
          kind: "reit",
          group: "03",
          code: "01",
          country_code: "249",
          currency: "USD",
          previous: { quantity: 0, cost: 0, foreign_cost: 0 },
          current: { quantity: 4, cost: 1100, foreign_cost: 200 },
          result: 110,
          foreign_tax: 33,
          foreign_tax_deductible: 16.5,
        },
        {
          symbol: "TNOTE30",
          name: "US Treasury Note 2030",
          kind: "treasury",
          group: "04",
          code: "02",
          country_code: "249",
          currency: "USD",
          previous: { quantity: 5, cost: 26000, foreign_cost: 5000 },
          current: { quantity: 5, cost: 26000, foreign_cost: 5000 },
          result: 285,
          foreign_tax: 0,
          foreign_tax_deductible: 0,
        },
        {
          symbol: "XMPL",
          name: "Exemplo Corp",
          kind: "stock",
          group: "03",
          code: "01",
          country_code: "249",
          currency: "USD",
          previous: { quantity: 10, cost: 5000, foreign_cost: 1000 },
          current: { quantity: 0, cost: 0, foreign_cost: 0 },
          result: 2140,
          foreign_tax: 162,
          foreign_tax_deductible: 81,
        },
      ],
      skipped: [{ subject: "Bond Corporativo", date: null, reason: "value_only", amount: null }],
      notices: ["payment_in_reais"],
      doubts: ["abroad_codes", "abroad_ptax_previous_day", "abroad_cost_quote", "abroad_average_cost", "abroad_foreign_tax_field"],
    };
  }
  if (year === 2026) {
    return {
      ...base,
      summary: {
        gains: 700,
        losses: 1030,
        income: 600,
        carried_in: 0,
        base: 270,
        rate: 0.15,
        tax_before_credit: 40.5,
        foreign_tax_paid: 180,
        credit: null,
        tax_due: null,
        carried_out: 0,
      },
      realizations: [
        {
          symbol: "LOSS",
          date: "2026-04-01",
          kind: "sale",
          quantity: 10,
          foreign_proceeds: 900,
          currency: "USD",
          ptax: { day: "2026-04-01", buy: 5.299, sell: 5.3 },
          proceeds: 4770,
          cost: 5800,
          result: -1030,
        },
        {
          symbol: "VOOX",
          date: "2026-08-03",
          kind: "sale",
          quantity: 2,
          foreign_proceeds: 280,
          currency: "USD",
          ptax: { day: "2026-08-03", buy: 4.999, sell: 5 },
          proceeds: 1400,
          cost: 700,
          result: 700,
        },
      ],
      incomes: [
        {
          symbol: "RLTY",
          name: "Realty Exemplo Trust",
          income: "reit_distribution",
          pay_date: "2026-06-15",
          gross: 600,
          foreign_tax: 180,
          credit_limit: 90,
          ptax: { day: "2026-06-15", buy: 5.199, sell: 5.2 },
        },
      ],
      assets: [
        {
          symbol: "LOSS",
          name: "Perda Exemplo Inc.",
          kind: "stock",
          group: "03",
          code: "01",
          country_code: "249",
          currency: "USD",
          previous: { quantity: 10, cost: 5800, foreign_cost: 1000 },
          current: { quantity: 0, cost: 0, foreign_cost: 0 },
          result: -1030,
          foreign_tax: 0,
          foreign_tax_deductible: 0,
        },
        {
          symbol: "RLTY",
          name: "Realty Exemplo Trust",
          kind: "reit",
          group: "03",
          code: "01",
          country_code: "249",
          currency: "USD",
          previous: { quantity: 4, cost: 1100, foreign_cost: 200 },
          current: { quantity: 4, cost: 1100, foreign_cost: 200 },
          result: 600,
          foreign_tax: 180,
          foreign_tax_deductible: 90,
        },
        {
          symbol: "VOOX",
          name: "Vanguard Exemplo ETF",
          kind: "etf",
          group: "07",
          code: "09",
          country_code: "249",
          currency: "USD",
          previous: { quantity: 2, cost: 700, foreign_cost: 130 },
          current: { quantity: 0, cost: 0, foreign_cost: 0 },
          result: 700,
          foreign_tax: 0,
          foreign_tax_deductible: 0,
        },
      ],
      notices: ["payment_in_reais"],
      doubts: ["abroad_codes", "abroad_cost_quote", "abroad_average_cost", "abroad_credit_with_loss", "abroad_foreign_tax_field"],
    };
  }
  return base;
}

const notCovered = (year: number) =>
  HttpResponse.json(
    {
      type: "urn:prumo:error:tax_year_not_covered",
      title: "Ano sem regra de IR",
      status: 422,
      code: "tax_year_not_covered",
      detail: `O Prumo tem a regra do exterior de 2024 a 2026 e ainda nao a de ${year}.`,
    },
    { status: 422, headers: { "Content-Type": "application/problem+json" } },
  );

export const taxAbroadHandlers = [
  http.get("/api/v1/tax/abroad/:year", ({ params }) => {
    const year = Number(params.year);
    if (!ABROAD_YEARS.includes(year)) return notCovered(year);
    return HttpResponse.json(sampleAbroad(year));
  }),
];
