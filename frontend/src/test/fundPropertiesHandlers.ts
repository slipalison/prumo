import { http, HttpResponse } from "msw";
import type { FundProperties, FundProperty, VacancyPoint } from "../api/fundPropertiesTypes";

let funds: Record<string, FundProperties> = {};

/** O que o servidor falso devolve em `GET /funds/{symbol}/properties` (cada teste começa sem nenhum). */
export function setFundProperties(symbol: string, data: FundProperties) {
  funds = { ...funds, [symbol]: data };
}

export function resetFundProperties() {
  funds = {};
}

/** Sem o fundo guardado, o servidor diz que não sabe qual é o fundo do código (a seção não monta). */
export function unknownFund(symbol: string): FundProperties {
  return {
    symbol,
    status: "unknown_fund",
    fund_type: null,
    reference_date: null,
    newest_reference_date: null,
    synced_at: null,
    revenue: { value: null, gap: "not_reported" },
    properties: [],
    vacancy_history: [],
  };
}

export const fundPropertiesHandlers = [
  http.get("/api/v1/funds/:symbol/properties", ({ params }) => {
    const symbol = String(params.symbol);
    return HttpResponse.json(funds[symbol] ?? unknownFund(symbol));
  }),
];

/** Um imóvel para renda acabado fictício; `overrides` troca o que o teste quer. */
export function sampleProperty(overrides: Partial<FundProperty> = {}): FundProperty {
  return {
    kind: "rental",
    name: "Torre Exemplo",
    address: "Rua Fictícia, 100 - Centro - São Paulo - SP",
    state: "SP",
    area: 10_000,
    vacancy: 0.05,
    delinquency: 0,
    revenue_share: 0.2,
    ...overrides,
  };
}

/** A vacância do fundo em `reference_date`, com a fração e os imóveis na média. */
export function vacancyPoint(reference_date: string, value: number | null, properties = 4): VacancyPoint {
  return {
    reference_date,
    vacancy: value === null ? { value: null, gap: "no_rental_property" } : { value, gap: null },
    properties: value === null ? 0 : properties,
  };
}

/**
 * Um fundo de tijolo fictício com quatro imóveis (dois em SP, um em PR e um
 * sem estado no endereço) e a receita informada (soma 90%): números inventados, só para os testes.
 */
export function sampleFundProperties(overrides: Partial<FundProperties> = {}): FundProperties {
  return {
    symbol: "KNRI11",
    status: "ok",
    fund_type: "brick",
    reference_date: "2026-09-30",
    newest_reference_date: "2026-09-30",
    synced_at: "2026-11-26T15:00:00Z",
    revenue: { value: 0.9, gap: null },
    properties: [
      sampleProperty({ name: "TORRE ALFA", address: "AV. EXEMPLO, 1000 - SÃO PAULO - SP", state: "SP", area: 12_000, vacancy: 0.1, revenue_share: 0.4 }),
      sampleProperty({ name: "Galpão Beta", address: "Rodovia Fictícia, km 5, Campinas/SP", state: "SP", area: 30_000, vacancy: 0, revenue_share: 0.3 }),
      sampleProperty({ name: "Centro Gama", address: "Rua do Teste, 20 - Curitiba - PR", state: "PR", area: 8_000, vacancy: 0.25, delinquency: 0.02, revenue_share: 0.15 }),
      sampleProperty({ name: "Loja Delta", address: "Rua Sem Estado, 3", state: null, area: 500, vacancy: 0, revenue_share: 0.05 }),
    ],
    vacancy_history: [
      vacancyPoint("2026-03-31", 0.062),
      vacancyPoint("2026-06-30", 0.05),
      vacancyPoint("2026-09-30", 0.041),
    ],
    ...overrides,
  };
}
