import type { AutoAnswer, AutoChange, AutoRules, Evidence } from "../api/autoAnswersTypes";

/** As regras como `GET /auto-rules` devolve (os rótulos do servidor). */
export const sampleAutoRules: AutoRules = {
  stocks: [
    { code: "roe_above_5_history", label: "ROE médio dos últimos 5 exercícios acima de 5%, sem nenhum ano negativo" },
    { code: "growth_5y_above_5", label: "Receita ou lucro crescendo mais de 5% ao ano (composto) nos últimos 5 exercícios" },
    { code: "net_debt_ebitda_below_2_5y", label: "Dívida líquida/EBITDA abaixo de 2 em cada um dos últimos 5 exercícios" },
    { code: "founded_30_years", label: "Constituída há 30 anos ou mais pelo cadastro da CVM (menos que isso fica sem resposta)" },
    { code: "dividend_history_5y", label: "Proventos (dividendos ou JCP) em cada um dos últimos 5 anos" },
    { code: "state_control", label: "Controle estatal pelo cadastro da CVM responde Não (controle privado fica sem resposta)" },
    { code: "profit_4_of_5_years", label: "Lucro em pelo menos 4 dos últimos 5 exercícios" },
    { code: "roe_average_5y_above_10", label: "ROE médio dos últimos 5 exercícios acima de 10%" },
    { code: "net_debt_ebitda_below_2", label: "Dívida líquida/EBITDA abaixo de 2 no exercício mais novo" },
  ],
  real_estate: [
    { code: "vacancy_below_10", label: "Vacância física abaixo de 10% no informe trimestral mais novo da CVM" },
    { code: "price_to_book_below_1", label: "P/VP abaixo de 1 com o último fechamento e o valor patrimonial do informe mensal" },
    { code: "liquidity_above_1m", label: "Volume médio negociado acima de R$ 1 milhão por dia nos últimos 30 pregões" },
    { code: "more_than_5_properties", label: "Mais de 5 imóveis no informe trimestral mais novo da CVM (terreno não conta)" },
    {
      code: "consistent_income_4y",
      label: "Proventos em pelo menos 44 dos últimos 48 meses (ou em cada um dos 4 anos, no fundo que não paga todo mês)",
    },
    {
      code: "yield_vs_type_median",
      label: "DY de 12 meses igual ou acima da mediana dos FIIs do mesmo tipo (tijolo, papel, híbrido, fundo de fundos)",
    },
    {
      code: "single_property_dependence",
      label: "Um imóvel só, ou um com 90% ou mais da receita, responde Não (inquilino não tem dado: o resto fica sem resposta)",
    },
  ],
  etf_core: [
    { code: "etf_fee_max", label: "Taxa total do ETF até 0,50% ao ano (EUA: prospecto na SEC; B3: estimativa pela despesa contábil do balancete da CVM)" },
    { code: "etf_tracking_12m", label: "Até 1 p.p. atrás do índice em 12 meses (EUA: N-CEN da SEC; B3: pelo preço de fechamento contra o índice)" },
    { code: "etf_net_assets_min", label: "Patrimônio acima de 100 milhões (B3: registro da CVM, em reais; EUA: N-PORT da SEC, em dólares)" },
    {
      code: "etf_age_min",
      label: "Começou há 3 anos ou mais (B3: constituição do fundo no registro da CVM; EUA: primeiro pregão no Yahoo Finance; BDR: sem dado aberto)",
    },
    {
      code: "etf_volume_30d_min",
      label: "Volume médio acima de R$ 1 milhão nos últimos 30 pregões (B3; nos EUA, em reais pelo câmbio do dia)",
    },
  ],
  etf_broad: [
    { code: "etf_holdings_min", label: "Pelo menos 50 ativos na carteira (CDA da CVM ou N-PORT da SEC)" },
    { code: "etf_top_weight_max", label: "O maior ativo pesa até 20% (CDA da CVM ou N-PORT da SEC)" },
    { code: "etf_top10_max", label: "Os 10 maiores somam até 50% (CDA da CVM ou N-PORT da SEC)" },
  ],
  etf_sector: [
    { code: "etf_top_weight_max", label: "O maior ativo pesa até 20% (CDA da CVM ou N-PORT da SEC)" },
    { code: "etf_turnover_max", label: "Giro da carteira até 50% no último ano (prospecto na SEC; na B3 não há dado aberto: fica sem resposta)" },
  ],
  etf_fixed_income: [
    { code: "etf_government_only", label: "Só títulos públicos federais na carteira (CDA da CVM; nos EUA fica sem resposta)" },
  ],
  etf_crypto: [],
  etf_foreign: [],
  etf_feeder: [],
};

/** ROE fictício de 2021 a 2025 com a média e a resposta. */
export function roeEvidence(values: number[], average: number): Evidence {
  return {
    source: "cvm_annual",
    period: { from: "2021", to: "2025" },
    facts: [
      ...values.map((v, i) => ({ label: String(2021 + i), value: String(v), unit: "percent" as const, key: false })),
      { label: "ROE médio", value: String(average), unit: "percent", key: true },
    ],
    reason: null,
  };
}

export function blankEvidence(reason: Evidence["reason"], source: Evidence["source"] = "cvm_annual"): Evidence {
  return { source, period: null, facts: [], reason };
}

export function autoAnswer(rule: string, answer: boolean | null, evidence: Evidence): AutoAnswer {
  return { rule, answer, evidence, computed_at: "2026-11-25T10:00:00Z" };
}

/** Uma mudança fictícia: o ROE médio caiu de 10,8% para 9,6% com o balanço novo. */
export function roeChange(questionId: string, changedAt: string): AutoChange {
  return {
    question_id: questionId,
    rule: "roe_average_5y_above_10",
    previous: true,
    answer: false,
    previous_evidence: roeEvidence([0.11, 0.1, 0.12, 0.1, 0.11], 0.108),
    evidence: roeEvidence([0.1, 0.12, 0.1, 0.11, 0.05], 0.096),
    changed_at: changedAt,
  };
}
