import { http, HttpResponse } from "msw";
import type { FundProperties, FundProperty } from "../api/fundPropertiesTypes";
import { sampleFundProperties, sampleProperty, unknownFund, vacancyPoint } from "../test/fundPropertiesHandlers";

/*
 * Os imóveis dos FIIs na demonstração: dois fundos fictícios, um que informa a
 * receita por imóvel (KNRI11, e o FAKE11 da página de qualquer ativo) e um que
 * não informa (HGLG11), com nomes em caixa
 * alta como a CVM traz, um imóvel sem estado no endereço e outros tipos
 * (em construção, terreno). Nomes, endereços e números INVENTADOS.
 */

const property = (overrides: Partial<FundProperty>): FundProperty => sampleProperty(overrides);

/** O fundo que informa a receita por imóvel: 12 imóveis em 5 estados (e um sem estado no endereço). */
function demoMixedFund(): FundProperties {
  return sampleFundProperties({
    properties: [
      property({ name: "TORRE FARIA NORTE", address: "AV. FICTÍCIA DO NORTE, 1500 - ITAIM - SÃO PAULO - SP", state: "SP", area: 21_400, vacancy: 0.02, delinquency: 0, revenue_share: 0.18 }),
      property({ name: "Edifício Praça Azul", address: "Rua das Palmeiras, 80, Centro, Rio de Janeiro - RJ", state: "RJ", area: 14_800, vacancy: 0.06, delinquency: 0.01, revenue_share: 0.14 }),
      property({ name: "GALPÃO LOGÍSTICO JUNDIAÍ I", address: "Rodovia Exemplo, km 61, Jundiaí/SP", state: "SP", area: 52_000, vacancy: 0, delinquency: 0, revenue_share: 0.13 }),
      property({ name: "Shopping Vale Verde", address: "Av. do Vale, 3000 - Belo Horizonte - MG", state: "MG", area: 33_000, vacancy: 0.04, delinquency: 0.02, revenue_share: 0.12 }),
      property({ name: "CENTRO EMPRESARIAL CURITIBA", address: "Rua Imaginária, 450 - Curitiba - PR", state: "PR", area: 9_600, vacancy: 0.11, delinquency: 0.03, revenue_share: 0.09 }),
      property({ name: "Agência Bancária Ipanema", address: "Rua Visconde Fictício, 12, Rio de Janeiro", state: null, area: 1_100, vacancy: 0, delinquency: 0, revenue_share: 0.08 }),
      property({ name: "GALPÃO LOGÍSTICO JUNDIAÍ II", address: "Rodovia Exemplo, km 63, Jundiaí/SP", state: "SP", area: 38_000, vacancy: 0, delinquency: 0, revenue_share: 0.07 }),
      property({ name: "Torre Porto Alegre", address: "Av. Fictícia Sul, 700, Porto Alegre-RS.", state: "RS", area: 7_400, vacancy: 0.2, delinquency: 0.05, revenue_share: 0.05 }),
      property({ name: "Loja Âncora Campinas", address: "Av. Imaginária Oeste, 90 - Campinas/SP", state: "SP", area: 4_300, vacancy: 0, delinquency: 0, revenue_share: 0.04 }),
      property({ name: "Ed. Santa Luzia - 3º andar", address: "Rua Santa Luzia, 200 - Belo Horizonte - MG", state: "MG", area: 1_900, vacancy: 0.35, delinquency: 0, revenue_share: 0.02 }),
      property({ kind: "rental_construction", name: "TORRE ÁGUAS CLARAS (OBRA)", address: "Av. das Águas, 10 - Brasília - DF", state: "DF", area: 12_000, vacancy: null, delinquency: null, revenue_share: null }),
      property({ kind: "land", name: "", address: "Estrada Fictícia, s/n - Sorocaba - SP", state: "SP", area: 80_000, vacancy: null, delinquency: null, revenue_share: null }),
    ],
    revenue: { value: 0.92, gap: null },
    vacancy_history: [
      vacancyPoint("2025-03-31", 0.081, 10),
      vacancyPoint("2025-06-30", 0.074, 10),
      vacancyPoint("2025-09-30", 0.069, 10),
      vacancyPoint("2025-12-31", 0.052, 10),
      vacancyPoint("2026-03-31", 0.048, 10),
      vacancyPoint("2026-06-30", 0.036, 10),
      vacancyPoint("2026-09-30", 0.032, 10),
    ],
  });
}

/** O fundo de galpões que não informa a receita por imóvel: o estado sai pela quantidade e o maior, pela área. */
function demoLogisticsFund(): FundProperties {
  const shed = (name: string, address: string, state: string | null, area: number, vacancy: number): FundProperty =>
    property({ name, address, state, area, vacancy, delinquency: 0, revenue_share: null });
  return sampleFundProperties({
    symbol: "HGLG11",
    properties: [
      shed("Galpão Cajamar A", "Rod. Fictícia, km 30, Cajamar - SP", "SP", 90_000, 0),
      shed("GALPÃO CAJAMAR B", "Rod. Fictícia, km 31, Cajamar - SP", "SP", 60_000, 0.08),
      shed("Galpão Extrema", "Av. Exemplo, 1000 - Extrema - MG", "MG", 45_000, 0),
      shed("GALPÃO SÃO JOSÉ DOS PINHAIS", "Rua Imaginária, 77, São José dos Pinhais - PR", "PR", 30_000, 0.15),
      shed("Galpão Duque de Caxias", "Rod. Fictícia, km 5, Duque de Caxias - RJ", "RJ", 25_000, 0),
      shed("Centro de Distribuição Norte", "Estrada do Norte, s/n", null, 18_000, 0.02),
    ],
    revenue: { value: null, gap: "not_reported" },
    vacancy_history: [
      vacancyPoint("2025-12-31", 0.024, 6),
      vacancyPoint("2026-03-31", 0.031, 6),
      vacancyPoint("2026-06-30", 0.028, 6),
      vacancyPoint("2026-09-30", 0.026, 6),
    ],
  });
}

export const demoFundPropertiesHandlers = [
  http.get("/api/v1/funds/:symbol/properties", ({ params }) => {
    const symbol = String(params.symbol);
    if (symbol === "KNRI11") return HttpResponse.json(demoMixedFund());
    // O FII da página de qualquer ativo (fora da carteira): a seção dos imóveis aparece lá também.
    if (symbol === "FAKE11") return HttpResponse.json({ ...demoMixedFund(), symbol });
    if (symbol === "HGLG11") return HttpResponse.json(demoLogisticsFund());
    return HttpResponse.json(unknownFund(symbol));
  }),
];
