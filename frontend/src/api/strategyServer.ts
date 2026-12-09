import type { CandidatePayer } from "./basketTypes";
import type { AssetClass } from "./types";
import type { IncomeMode, ObjectiveKind, Projection, ReceivedEta } from "./objectivesTypes";
import type { WireBasket } from "./basketWire";
import type { GoalVerdict, HeadlineBasis, StoredStrategy, StrategyCurvePoint, StrategySensitivityRow } from "./strategyTypes";

/*
 * A resposta de `GET /objectives/{id}/strategies` como o servidor a manda
 * (docs/api.md, "Estratégias de aporte"). A tela não lê esta forma: o
 * adaptador (`strategyAdapter.ts`) monta dela o que as visões usam.
 */

/**
 * Uma linha do "E se": `path` é o índice em `strategies` do caminho cujo
 * rendimento é a linha (`null` nas linhas fixas e na premissa).
 */
export type ServerSensitivityRow = Omit<StrategySensitivityRow, "path_id" | "eta"> & { path: number | null; eta: Projection };

/** A estratégia como a API a devolve: achatada, `classes` vazio no balanceado. */
export type ServerStrategy = StoredStrategy;

export type ServerObjectiveRef = {
  id: string;
  kind: ObjectiveKind;
  asset_class: AssetClass | null;
  income_mode: IncomeMode | null;
  target: number;
  achieved: boolean;
};

/** `income_capacity` (também em `GET /objectives`, na meta de renda). */
export type ServerIncomeCapacity = {
  monthly: number;
  monthly_12m: number;
  floor: number;
  floor_12m: number;
  floor_month: number;
  months: number[];
  months_12m: number[];
  covered_months: number;
  missing: number;
  missing_12m: number;
  bases_diverge: boolean;
  stopped: string[];
  history_pending: string[];
  insufficient_history: string[];
  /** Ativos sem nenhum provento conhecido: contam zero. */
  never_paid: string[];
  no_data: string[];
};

export type ServerClassEffect = { asset_class: AssetClass; target_percent: number; percent_before: number; percent_after: number; added: number };

export type ServerGoalEffect = {
  invested: number;
  unallocated: number;
  distance_before: number | null;
  distance_after: number | null;
  verdict: GoalVerdict | null;
  turning_point: number | null;
  moves_away_from_start: boolean;
  back_to_target_before: number;
  back_to_target_after: number;
  needs_selling_after: AssetClass[];
  largest_asset_after: { asset_id: string; symbol: string; percent: number } | null;
  max_asset_percent: number | null;
  top_payers_percent_after: number | null;
  income_added: number;
  income_added_12m: number;
  income_after: number;
  income_after_12m: number;
  floor_after: number;
  floor_after_12m: number;
  months_after: number[];
  classes: ServerClassEffect[];
};

export type ServerCapitalReason = "already_there" | "no_yield" | "nothing_to_buy" | "not_reached" | "uncovered_months" | "not_this_objective";

export type ServerCapital = {
  capital: number | null;
  reason: ServerCapitalReason | null;
  capital_12m: number | null;
  reason_12m: ServerCapitalReason | null;
  binding_months: number[];
  uncovered_months: number[];
  unallocated: number;
};

export type ServerProjectionPair = { today: Projection; nominal: Projection };
export type ServerEta = { pessimistic: ServerProjectionPair; base: ServerProjectionPair; optimistic: ServerProjectionPair };
export type ServerRequiredEntry = { amount: number | null; already_enough: boolean; reason: "no_yield" | "uncovered_month" | "out_of_reach" | null };
export type ServerRequired = { today: ServerRequiredEntry; nominal: ServerRequiredEntry };

export type ServerBuy = { asset_id: string; symbol: string; asset_class: AssetClass; value_once: number; value_path: number };

export type ServerHeadlineTime = { months: number; date: string; from?: string | null; to?: string | null };

/**
 * `headline` (brief 2026-12-09, contrato de Valor e Tempo): o dinheiro vem em
 * número, como o resto da API (`decimal_out`). `capital` é `null` sem capital
 * (o motivo fica em `capital.reason` da entrada); `time`, `null` quando a
 * leitura de hoje ou a nominal não chega; `from`/`to`, `null` quando o
 * otimista ou o pessimista não chega em 100 anos.
 */
export type ServerHeadline = {
  basis: HeadlineBasis;
  capital: number | null;
  monthly: number;
  time: { today: ServerHeadlineTime; nominal: ServerHeadlineTime } | null;
  received: { months: number; date: string } | null;
  contributed: number | null;
  deadline_monthly: number | null;
};

/** Um aviso do plano do caminho; a tela só lê `class_blocked` (`reason: excluded` = a classe não paga, no objetivo de renda). */
export type ServerEntryNotice = { code: string; asset_class?: AssetClass; amount?: number; reason?: string };

export type ServerStrategyEntry = ServerStrategy & {
  custom: boolean;
  chosen: boolean;
  net_yield_percent: number | null;
  net_yield_12m_percent: number | null;
  capital: ServerCapital;
  capital_other_mode: ServerCapital | null;
  bases_diverge: boolean;
  eta: ServerEta | null;
  eta_12m: ServerEta | null;
  required_contribution: ServerRequired | null;
  required_contribution_12m: ServerRequired | null;
  goal_effect_once: ServerGoalEffect;
  goal_effect_path: ServerGoalEffect | null;
  buys: ServerBuy[];
  /**
   * A curva do cenário base com o aporte da premissa (visão "No tempo"), na
   * mesma grade de meses em todos os caminhos: a medida do objetivo em reais
   * da época (`base`) e de hoje (`base_today`).
   */
  curve: StrategyCurvePoint[];
  /** Os avisos do plano daquele caminho (o mesmo formato de `notices` do `POST /plans`); a tela lê o `class_blocked`. */
  notices: ServerEntryNotice[];
  /** Só na cesta (frente H): os membros por classe (contrato da H-back); `null` nos outros. */
  basket?: WireBasket | null;
  /** Valor e Tempo do caminho; ausente no servidor de antes, `null` sem objetivo. */
  headline?: ServerHeadline | null;
};

export type ServerMark = {
  code: string;
  percent: number | null;
  years: number | null;
  window: number | null;
  amount: number | null;
  yahoo: number | null;
  b3: number | null;
};

export type ServerAssetYield = {
  asset_id: string;
  symbol: string;
  asset_class: AssetClass;
  price: number | null;
  windows: Array<number | null>;
  years: number;
  average_gross: number | null;
  recent_gross: number | null;
  net_factor: number | null;
  unit_income: number | null;
  unit_income_12m: number | null;
  yield_percent: number | null;
  yield_12m_percent: number | null;
  marks: ServerMark[];
  /** Os índices em `strategies` dos caminhos que compram o ativo; no objetivo de renda, vazio para quem não paga. */
  in_strategies: number[];
  /** Se paga provento; ausente no servidor de antes do campo. */
  payer?: CandidatePayer | null;
};

export type ServerStrategies = {
  objective: ServerObjectiveRef;
  /** `AAAA-MM-DD`. */
  today: string;
  amount: number;
  /** O prazo da conta, `AAAA-MM`: o da consulta, senão o guardado. */
  deadline: string | null;
  /** `query` (só para ver) ou `saved`; `null` sem prazo. */
  deadline_source: "query" | "saved" | null;
  /** O prazo guardado no objetivo (`target_date`). */
  saved_deadline: string | null;
  /** O prazo guardado já passou (ou é o mês de hoje): sem conta para ele. */
  deadline_passed: boolean;
  deadline_months: number | null;
  /** As premissas, como em `GET /objectives`; a tela lê o aporte e o valor de partida. */
  assumptions: { monthly_contribution?: number; starting_value?: number | null } & Record<string, unknown>;
  /** Só na meta de renda. */
  capacity: ServerIncomeCapacity | null;
  /** Só na meta de renda: o recebido nos 12 meses fechados no modo dela (a base do "faltam", decisão do dono de 2026-12-04). */
  received?: number | null;
  /** Só na meta de renda com o recebido abaixo da meta: quando ele chega lá só com os ativos de hoje. */
  received_eta?: ReceivedEta | null;
  distance_now: number | null;
  back_to_target_now: { amount: number; needs_selling: AssetClass[] };
  classes: Array<{ asset_class: AssetClass; value: number; percent: number; target_percent: number }>;
  strategies: ServerStrategyEntry[];
  assets: ServerAssetYield[];
  chosen: ServerStrategy | null;
  /** O "E se o rendimento (ou a rentabilidade) for outro". */
  sensitivity: ServerSensitivityRow[];
  sources: { income_updated_at: string | null; quotes_updated_at: string | null; tax_rule_year: number };
};
