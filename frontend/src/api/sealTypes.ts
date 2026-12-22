/**
 * O Selo Prumo (docs/selo.md): quatro critérios de uma ação ou de um FII da
 * B3, com os limites e as notas de segmento da pessoa. Percentual vem em
 * unidade de percentual (`5` = 5%) em tudo do selo, `facts` incluso: a
 * evidência das respostas automáticas manda fração, e `factValue` não serve
 * aqui. Código que a tela não conhece chega como texto e ganha a frase de
 * reserva (`features/seal/sealText.ts`).
 */

export const SEAL_LEVELS = ["all_met", "caveat", "attention", "not_met", "incomplete", "none"] as const;
export type SealLevelCode = (typeof SEAL_LEVELS)[number];

export const SEAL_STATES = ["met", "caution", "unmet", "missing", "not_applicable"] as const;
export type SealState = (typeof SEAL_STATES)[number];

export type SealKind = "company" | "fund";

/** Os critérios de cada tipo, na ordem do contrato (a da tela). */
export const COMPANY_CRITERIA = ["profit", "debt", "tag_along", "segment"] as const;
export const FUND_CRITERIA = ["vacancy", "properties", "leverage", "segment"] as const;
export type SealCriterionCode = (typeof COMPANY_CRITERIA)[number] | (typeof FUND_CRITERIA)[number];

/** Por que o ativo não tem selo (`level: "none"`). */
export const SEAL_NONE_REASONS = ["paper_fund", "fund_of_funds", "unknown_fund_type", "etf", "not_b3", "no_data", "pending"] as const;
export type SealNoneReason = (typeof SEAL_NONE_REASONS)[number];

/** Por que um critério ficou sem dado ou não se aplica. */
export const SEAL_REASONS = [
  "insufficient_history",
  "stale_data",
  "missing_figure",
  "no_listing_date",
  "no_governance_data",
  "no_tag_along_data",
  "tag_along_conflict",
  "no_governance_report",
  "tag_along_not_read",
  "segment_not_graded",
  "debt_may_be_elsewhere",
  "no_quarterly_report",
  "no_properties",
  "implausible",
  "no_monthly_report",
  "no_net_assets",
  "financial_template",
  "holding",
] as const;
export type SealReason = (typeof SEAL_REASONS)[number];

export const SEAL_NOTES = ["legal_minimum", "recently_listed", "negative_ebitda", "other_payables"] as const;
export type SealNoteCode = (typeof SEAL_NOTES)[number];

export const SEAL_SOURCES = ["cvm_annual", "b3_governance", "cvm_reference_form", "cvm_fund_monthly", "cvm_fund_quarterly", "person"] as const;
export type SealSource = (typeof SEAL_SOURCES)[number];

/** As três notas de segmento, na ordem fixa da tela. */
export const SEAL_GRADES = ["perennial", "intermediate", "unstable"] as const;
export type SealGrade = (typeof SEAL_GRADES)[number];

/** Onde a nota vale; a mais específica vence (ativo, segmento, setor). */
export type SealScope = "sector" | "segment" | "fund_segment" | "asset";

export type SealUnit = "years" | "multiple" | "percent" | "count";

export type SealFact = {
  label: string;
  /** Decimal em texto; `null` quando o dado não traz o número. */
  value: string | null;
  unit: string;
  /** O número que decide o estado. */
  key: boolean;
  /** O dia da leitura (`AAAA-MM-DD`), só nos três fatos do tag along declarado; sem a leitura, não vem. */
  date?: string;
};

export type SealCriterion = {
  criterion: SealCriterionCode;
  state: SealState;
  reason: string | null;
  value: number | null;
  unit: SealUnit | null;
  /** Os limites da pessoa; `listed_*` só no lucro; `null` no segmento. */
  limits: { met: number; caution: number; listed_met?: number; listed_caution?: number } | null;
  facts: SealFact[];
  period: { from: string; to: string } | null;
  source: string | null;
  note: string | null;
  /** Só no lucro: o tempo em bolsa. */
  listed_years?: number | null;
  listed_since?: string | null;
  /** Só no segmento: a nota que vale, de onde ela veio e onde o ativo está. */
  grade?: SealGrade | null;
  grade_scope?: SealScope | null;
  sector?: string | null;
  subsector?: string | null;
  segment?: string | null;
  segment_key?: string | null;
};

export type SealCounts = Record<SealState, number>;

export type Seal = {
  symbol: string;
  kind: SealKind | null;
  level: SealLevelCode;
  /** O motivo de `none`; `null` nos outros níveis. */
  reason: string | null;
  counts: SealCounts;
  criteria: SealCriterion[];
  computed_at: string | null;
};

export type SealsPage = { computed_at: string | null; seals: Record<string, Seal> };

/** O selo da linha do Rastreador: o nível, sem as contas. */
export type SealBrief = {
  level: SealLevelCode;
  reason: string | null;
  counts: SealCounts;
  states: Partial<Record<SealCriterionCode, SealState>>;
};

/** Quantos papéis há em cada nível no universo pedido; as seis chaves sempre. */
export type SealFacets = Record<SealLevelCode, number>;

export const SEAL_LIMIT_KEYS = [
  "profit_met_years",
  "profit_caution_years",
  "listed_met_years",
  "listed_caution_years",
  "debt_met_max",
  "debt_caution_max",
  "tag_along_met_min",
  "tag_along_caution_min",
  "vacancy_met_max",
  "vacancy_caution_max",
  "properties_met_min",
  "properties_caution_min",
  "leverage_met_max",
  "leverage_caution_max",
] as const;
export type SealLimitKey = (typeof SEAL_LIMIT_KEYS)[number];

export type SealLimit = {
  key: SealLimitKey;
  criterion: SealCriterionCode;
  kind: SealKind;
  role: "met" | "caution";
  /** `max`: atende quem fica até o limite; `min`: quem chega a ele. */
  bound: "max" | "min";
  unit: SealUnit;
  value: number;
  default: number;
  min: number;
  max: number;
  integer: boolean;
  custom: boolean;
};

export type SealGradeEntry = { scope: SealScope; key: string; grade: SealGrade };

/** Um segmento só tem chave com o subsetor e o nome, então os dois sempre vêm. */
export type SealSegment = { key: string; subsector: string; name: string; count: number; examples?: string[] };
export type SealSector = { name: string; count: number; segments: SealSegment[] };
/** `name: null`: o administrador não declara o segmento (`key: "none"`). */
export type SealFundSegment = { key: string; name: string | null; count: number; examples?: string[] };

export type SealCoverage = { companies: number; companies_graded: number; funds: number; funds_graded: number };

export type SealSettings = {
  limits: SealLimit[];
  grades: SealGradeEntry[];
  catalog: { sectors: SealSector[]; fund_segments: SealFundSegment[] };
  coverage: SealCoverage;
};

/** Uma nota no pedido; `grade: null` tira a nota. */
export type SealGradeChange = { scope: SealScope; key: string; grade: SealGrade | null };

/** O pedido de mudança: só o que muda; `null` num limite volta ao padrão. */
export type SealPatch = { limits?: Partial<Record<SealLimitKey, number | null>>; grades?: SealGradeChange[] };
