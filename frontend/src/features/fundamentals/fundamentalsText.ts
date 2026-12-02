import type { AnalysisRuleId } from "../../api/analysisTypes";
import type { AccountTemplate, FundamentalsGap, UnsupportedReason } from "../../api/fundamentalsTypes";

/** O que a pessoa lê no lugar de um número que falta. */
export const GAP_TEXT: Record<FundamentalsGap, string> = {
  financial_template: "não se aplica a banco ou seguradora",
  unknown_template: "plano de contas que o Prumo não reconhece",
  not_reported: "a conta não veio no balanço",
  no_filing: "sem balanço do exercício na CVM",
  non_positive_base: "base zero ou negativa (patrimônio, EBITDA ou receita)",
  non_positive_endpoint: "zero ou negativo numa das pontas (prejuízo, ou nenhum provento): a taxa não tem sentido",
  insufficient_history: "falta histórico para a conta (exercícios, pregões ou anos de proventos)",
  no_quote: "sem cotação",
  no_rental_property: "o fundo não declara imóvel para renda",
  no_quarterly_report: "o fundo não aparece no informe trimestral",
  no_shares: "sem o número de ações ou de cotas",
  holding: "não se aplica a holding (o lucro vem das participações)",
  implausible: "valor informado fora do possível (erro de preenchimento)",
  tax_rate_undefined: "taxa efetiva de IR fora de 0 a 100% (crédito fiscal ou prejuízo antes do IR): sem a taxa da própria companhia",
  share_classes: "mais de uma classe de ação listada: o valor de mercado pelo preço de uma classe vezes a contagem da SEC engana",
  foreign_issuer: "emissor estrangeiro (20-F): o papel nos EUA costuma ser um ADR, e a SEC não publica quantas ações cada ADR representa",
  not_computable: "pede ajustes que cada empresa define e que o dado estruturado não traz: o Prumo não chuta",
};

/** Por que um indicador de empresa não se aplica. */
export type NotApplicableReason = "bank" | "insurer" | "holding";

/** Por que receita, margens, dívida e EBITDA não se aplicam à companhia; `null` se se aplicam. */
export function notApplicableReason(template: AccountTemplate, holding: boolean): NotApplicableReason | null {
  if (template === "bank") return "bank";
  if (template === "insurer") return "insurer";
  return holding ? "holding" : null;
}

/** O sinal à frente de um crescimento: mais, menos (o tipográfico) ou nada no zero. */
export function growthSign(value: number): string {
  if (value > 0) return "+";
  return value < 0 ? "−" : "";
}

/** O motivo diz "não se aplica" (banco, seguradora, holding), e não "número que falta". */
export function isNotApplicable(gap: FundamentalsGap | null): boolean {
  return gap === "financial_template" || gap === "holding";
}

/** A dica de "não se aplica": por que o número enganaria. */
export const NOT_APPLICABLE_TEXT: Record<NotApplicableReason, string> = {
  bank: "Banco: o plano de contas da CVM para instituição financeira não tem receita líquida, dívida nem EBITDA. O que vale para ele é lucro, patrimônio e ROE.",
  insurer:
    "Seguradora: o plano de contas da CVM para seguradora não tem receita líquida, dívida nem EBITDA. O que vale para ela é lucro, patrimônio e ROE.",
  holding:
    "Holding: o lucro vem das participações, não da receita; margem, dívida sobre EBITDA e crescimento da receita não se aplicam.",
};

/** A dica quando só se sabe que é instituição financeira (o motivo `financial_template`). */
export const FINANCIAL_TEMPLATE_TEXT =
  "Banco ou seguradora: o plano de contas da CVM para instituição financeira não tem receita líquida, dívida nem EBITDA. O que vale é lucro, patrimônio e ROE.";

/** Por que o ativo não tem fundamentos. */
export const UNSUPPORTED_TEXT: Record<UnsupportedReason, string> = {
  not_listed_on_b3: "Fora da B3: a CVM não tem balanço deste ativo.",
  exchange_traded_product: "ETF ou BDR: não entrega balanço à CVM.",
  no_cvm_code: "A B3 não informa código CVM para este papel (um ETF, talvez): sem balanço para mostrar.",
  no_filings: "A CVM não tem DFP nem ITR desta companhia nos últimos anos.",
  fund_not_found: "O fundo não aparece no informe mensal da CVM.",
  pending: "Buscando os dados na CVM. Volte em alguns minutos.",
  sec_disabled: "A leitura da SEC (os balanços das empresas dos EUA) está desligada neste servidor: falta a identificação que a SEC exige.",
  not_in_sec: "A SEC não tem balanço deste papel (um ETF ou fundo, talvez): sem fundamentos para mostrar.",
};

/**
 * O corte por ativo de uma regra de Qualidade da Análise: o número que a regra
 * usa para dizer se a empresa ou o fundo passa. Os cortes são do Prumo (as
 * constantes de `backend/src/domain/analysis/quality.rs`, as mesmas que o
 * texto das regras cita); a regra ligada é a escolha da pessoa.
 */
export type QualityCut = {
  rule: AnalysisRuleId;
  /** O corte, na unidade do número da folha (fração no ROE e na vacância, vezes na dívida, razão no P/VP). */
  limit: number;
  /** Como o corte se escreve: "10%", "3,0×", "1,10", "15%". */
  label: string;
};

export const QUALITY_CUTS = {
  roe: { rule: "quality_roe", limit: 0.1, label: "10%" },
  leverage: { rule: "quality_leverage", limit: 3, label: "3,0×" },
  priceToBook: { rule: "quality_fii_pvp", limit: 1.1, label: "1,10" },
  vacancy: { rule: "quality_fii_vacancy", limit: 0.15, label: "15%" },
} as const satisfies Record<string, QualityCut>;

/**
 * O número contra o corte da regra da pessoa, em texto neutro (sem verde nem
 * vermelho: a folha informa, a Análise é quem diz o que passa): "acima da
 * regra de 10%". Curto para caber numa linha da coluna. Sem a regra ligada, ou
 * sem o número, nada.
 */
export function cutNote(cut: QualityCut, value: number | null, enabled: ReadonlySet<AnalysisRuleId>): string | null {
  if (value === null || !enabled.has(cut.rule)) return null;
  const diff = value - cut.limit;
  if (Math.abs(diff) < 1e-9) return `igual à regra de ${cut.label}`;
  return `${diff > 0 ? "acima" : "abaixo"} da regra de ${cut.label}`;
}
