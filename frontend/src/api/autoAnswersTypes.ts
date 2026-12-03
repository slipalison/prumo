// Respostas automáticas do checklist (docs/api.md § Respostas automáticas,
// docs/respostas-automaticas.md). Espelho exato do JSON.

/** O código de uma regra (`GET /auto-rules`). */
export type AutoRuleCode = string;

export type AutoRule = { code: AutoRuleCode; label: string };

/** As regras de cada checklist; as de ETF faltam em servidor de antes delas. */
export type AutoRules = { stocks: AutoRule[]; real_estate: AutoRule[] } & Partial<
  Record<"etf_core" | "etf_broad" | "etf_sector" | "etf_fixed_income" | "etf_crypto" | "etf_foreign" | "etf_feeder", AutoRule[]>
>;

export type EvidenceSource =
  | "cvm_annual"
  | "cvm_registry"
  | "dividends"
  | "cvm_fund_quarterly"
  | "cvm_fund_monthly"
  | "b3_trading"
  | "fund_types"
  | "sec_annual"
  | "sec_registry"
  | "sec_filing"
  | "us_trading"
  | "yahoo_chart"
  | "cvm_fund_registry"
  | "cvm_portfolio"
  | "cvm_expense_estimate"
  | "b3_price_tracking"
  | "sec_ncen"
  | "sec_risk_return"
  | "sec_nport"
  | "none";

export type EvidenceUnit = "percent" | "multiple" | "brl" | "usd" | "count" | "years" | "date" | "text";

/** Um número da evidência; `value` vem como texto (decimal com ponto, data ISO ou texto da fonte). */
export type EvidenceFact = { label: string; value: string; unit: EvidenceUnit; key: boolean };

export type EvidenceReason =
  | "not_listed_on_b3"
  | "no_cvm_data"
  | "pending"
  | "insufficient_history"
  | "stale_data"
  | "not_applicable"
  | "missing_figure"
  | "young_registration"
  | "no_registration_date"
  | "private_control"
  | "no_control_data"
  | "mixed_dividends"
  | "no_dividend_data"
  | "no_quote"
  | "no_traded_value"
  | "wrong_kind"
  | "no_fund_type"
  | "small_group"
  | "no_tenant_data"
  | "sec_disabled"
  | "no_sec_data"
  | "no_founding_data_us"
  | "no_control_data_us"
  | "no_occupancy_data"
  | "gaap_book_value"
  | "no_us_universe"
  | "etf_data_pending"
  | "not_an_etf"
  | "index_not_open"
  | "confidential_portfolio"
  | "no_ledger_data"
  | "estimate_near_threshold"
  | "not_an_index_fund"
  | "no_open_data"
  | "feeder_fund"
  | "unadjusted_price";

export type Evidence = {
  source: EvidenceSource;
  /** Anos (`"2021"`) ou datas ISO. */
  period: { from: string; to: string } | null;
  facts: EvidenceFact[];
  /** Só na resposta em branco. */
  reason: EvidenceReason | null;
};

/** A resposta automática de uma pergunta para um ativo. */
export type AutoAnswer = {
  rule: AutoRuleCode;
  /** `null` = sem resposta (o motivo em `evidence.reason`). */
  answer: boolean | null;
  evidence: Evidence;
  computed_at: string | null;
};

/** Uma mudança da automática numa pergunta que conta na nota. */
export type AutoChange = {
  question_id: string;
  rule: AutoRuleCode;
  previous: boolean | null;
  answer: boolean | null;
  previous_evidence: Evidence;
  evidence: Evidence;
  changed_at: string;
};

export type AdoptRequest = { apply: boolean; asset_ids?: string[] };

export type AdoptHandover = { question_id: string; prompt: string; from: boolean; to: boolean };

export type AdoptAsset = {
  asset_id: string;
  label: string;
  score_before: number;
  score_source_before: "checklist" | "manual" | "none";
  score_after: number;
  score_source_after: "checklist" | "manual" | "none";
  changed: number;
  handovers: AdoptHandover[];
};

export type AdoptResult = {
  applied: boolean;
  handed_over: number;
  changed: number;
  scores_changed: number;
  assets: AdoptAsset[];
};
