import type { Evidence, EvidenceReason } from "./autoAnswersTypes";
import type { BasketExclusion, BasketFacets, BasketSettings, CandidatePayer, CriteriaMarket, CriteriaReading, OffClass } from "./basketTypes";
import type { YieldMark } from "./strategyTypes";
import type { AssetClass } from "./types";

/*
 * A cesta e a régua como o servidor as manda (contrato da H-back,
 * `metas-pesquisa/contrato-f2.md`, seção "Frente H-back"). A tela não lê esta
 * forma: o adaptador (`basketAdapter.ts`) monta dela o que as visões usam.
 */

/** A régua que mediu (o servidor manda a família; o mercado diz se é a dos EUA). */
export type WireScale = "stocks" | "real_estate" | "etf";

/** O tipo do papel: ação, unit, FII ou ETF da B3; ação, REIT ou ETF dos EUA. */
export type WireKind = "stock" | "unit" | "fund" | "etf" | "reit";

/** `CriteriaDto`: "Seus critérios" de um ativo, a mesma conta dentro e fora da carteira. */
export type WireCriteria = {
  scale: WireScale;
  yes: number;
  no: number;
  no_data: number;
  out_of_scale: number;
  rules: number;
  answered: number;
  calculable_score: number;
  adherence_percent: number | null;
  coverage_percent: number | null;
  sufficient: boolean;
  in_portfolio: boolean;
  full_score: number | null;
  full_score_range: { min: number; max: number } | null;
  questions: number;
};

/** `RowYieldDto`, achatado nas linhas da cesta e do `study`. */
export type WireRowYield = {
  yield_percent: number | null;
  yield_12m_percent: number | null;
  windows: Array<number | null>;
  years: number;
  marks: YieldMark[];
  income_pending: boolean;
};

export type WireSkip = { code: "same_issuer"; same_issuer_as: string } | { code: "segment_full"; segment: string } | { code: "same_index"; same_index_as: string };

export type WireStatus = "selected" | "skipped" | "eligible" | "excluded";

/** Uma linha de `GET /strategies/candidates` (e dos membros em `basket.classes[].members`). */
export type WireCandidate = WireRowYield & {
  symbol: string;
  market: CriteriaMarket;
  name: string;
  /** `null`: só na carteira, sem tipo conhecido (a classe diz a família). */
  kind: WireKind | null;
  asset_class: AssetClass;
  in_portfolio: boolean;
  asset_id: string | null;
  needs_study: boolean;
  criteria: WireCriteria | null;
  liquidity: number | null;
  price: number | null;
  price_date: string | null;
  issuer: string | null;
  segment: string | null;
  status: WireStatus;
  selected: boolean;
  rank: number | null;
  excluded_reason: BasketExclusion | null;
  skipped_reason: WireSkip | null;
  weight_percent: number | null;
  /** O estado da leitura da SEC (`study_list::{company_status, etf_status}`); ausente = pronta. */
  reading?: CriteriaReading;
  /** Se paga proventos (`payer()` do domínio); ausente no servidor de antes. */
  payer?: CandidatePayer;
};

/** `facets`: as contagens da classe inteira, sem filtro. */
export type WireFacets = BasketFacets;

export type WireCandidatesPage = {
  asset_class: AssetClass;
  objective_id: string | null;
  income_objective: boolean;
  /** A regra que montou a cesta: a guardada ou a "só para ver" da consulta. */
  settings: BasketSettings;
  /** A regra veio da consulta (`basket_size`, `min_liquidity`, `max_per_segment`) e não foi guardada. */
  preview: boolean;
  criteria_count: number;
  total: number;
  members: number;
  eligible: number;
  excluded: number;
  incomplete: boolean;
  /** Linhas depois dos filtros, antes da página; ausente no servidor de antes. */
  matched?: number;
  facets?: WireFacets;
  page: number;
  page_size: number;
  rows: WireCandidate[];
};

/** `basket` de uma entrada de `GET /objectives/{id}/strategies`. */
export type WireBasket = {
  in_portfolio: number;
  outside: number;
  classes: Array<{ asset_class: AssetClass; share: number; total: number; eligible: number; incomplete: boolean; members: WireCandidate[] }>;
};

/** Um membro de fora em `study` do `POST /plans`. */
export type WireStudy = WireRowYield & {
  symbol: string;
  market: CriteriaMarket;
  asset_class: AssetClass;
  name: string;
  kind: WireKind | null;
  needs_study: boolean;
  criteria: WireCriteria | null;
  reading?: CriteriaReading;
};

export type WirePlacement = "yes" | "no" | "no_data" | "out_of_scale";

export type WireQuestion = {
  question_id: string;
  checklist: string;
  prompt: string;
  rule: string;
  rule_label: string;
  answer: boolean | null;
  placement: WirePlacement;
  reason: EvidenceReason | null;
  evidence: Evidence | null;
  computed_at: string | null;
};

/** `GET /market/assets/{s}/criteria` e `GET /market/us/{s}/criteria`. */
export type WireAssetCriteria = {
  symbol: string;
  market: CriteriaMarket;
  asset_class: AssetClass;
  in_portfolio: boolean;
  asset_id: string | null;
  needs_study: boolean;
  criteria: WireCriteria | null;
  questions: WireQuestion[];
  manual_questions: number;
  reading?: CriteriaReading;
  /** ETF da B3 que não cabe em classe nenhuma (ouro, prata, futuro de commodity ou de moeda); ausente no resto. */
  off_class?: OffClass;
};
