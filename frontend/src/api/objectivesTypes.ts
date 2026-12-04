// Espelho do JSON de `/objectives` (docs/api.md § Objetivos; método em docs/projecao.md).

import type { AssetClass } from "./types";
import type { ServerIncomeCapacity } from "./strategyServer";
import type { StoredStrategy } from "./strategyTypes";

/** Patrimônio total, valor numa classe ou a meta de renda mensal (uma por pessoa). */
export type ObjectiveKind = "net_worth" | "class_value" | "monthly_income";

/** O que a meta de renda mede: a média por mês ou o menor mês de 12. */
export type IncomeMode = "average" | "floor";

/** De onde veio a rentabilidade real usada na conta. */
export type ReturnSource = "informed" | "performance" | "cdi_focus" | "cdi_net" | "fallback";

/** De onde veio o aporte mensal usado na conta. */
export type ContributionSource = "informed" | "ledger";

/** De onde veio a inflação usada na conta. */
export type InflationSource = "informed" | "focus" | "ipca_12m" | "target";

/** Premissa sem outra fonte além do padrão. */
export type PremiseSource = "informed" | "default";

/**
 * De onde veio o rendimento do dinheiro novo: informado, medido na carteira
 * (patrimônio e classe) ou, na meta de renda, o do caminho pela meta da
 * carteira na média de até 5 anos (`scenario`).
 */
export type YieldSource = "informed" | "measured" | "scenario";

/** O que a pessoa informou; `null` = o padrão. Taxas em % ao ano. */
export type ObjectivePremises = {
  monthly_contribution: number | null;
  real_return: number | null;
  inflation: number | null;
  reinvest_income: boolean | null;
  income_growth: number | null;
  income_yield: number | null;
  scenario_spread: number | null;
};

/** O que a conta usou, sempre à vista. Taxas em % ao ano. */
export type Assumptions = {
  /** Reais de hoje por mês. */
  monthly_contribution: number;
  contribution_source: ContributionSource;
  /**
   * Com o aporte do livro (`ledger`): de quantos meses sai a média do dinheiro
   * novo (1 a 12; 0 sem compra). `null` com o aporte informado.
   */
  contribution_months: number | null;
  real_return_percent: number;
  return_source: ReturnSource;
  inflation_percent: number;
  inflation_source: InflationSource;
  reinvest_income: boolean;
  reinvest_source: PremiseSource;
  income_growth_percent: number;
  income_growth_source: PremiseSource;
  income_yield_percent: number;
  income_yield_source: YieldSource;
  scenario_spread_percent: number;
  spread_source: PremiseSource;
  /**
   * O valor de hoje e a renda mensal de partida: na meta de renda, a
   * capacidade pela média de até 5 anos; no resto, a estimativa da Renda.
   */
  starting_value: number;
  starting_income: number;
  /** Só na meta de renda: a renda de partida pelos 12 meses (a estimativa da Renda), ao lado. */
  starting_income_12m: number | null;
  /** Só na meta de renda: o rendimento do dinheiro novo pelos 12 meses, % ao ano. */
  income_yield_12m_percent: number | null;
};

export type ProjectionState = "reached" | "eta" | "unreachable" | "beyond";

export type Projection = {
  state: ProjectionState;
  /** Meses até a meta, só em `eta`. */
  months: number | null;
  /** `AAAA-MM`, só em `eta`. */
  month: string | null;
  /**
   * Só em `unreachable`: onde a conta estaciona, em reais de hoje (o valor, ou a
   * renda por mês na meta de renda), abaixo da meta; `null` sem teto.
   */
  ceiling: number | null;
};

/** A data de um cenário com a meta lida dos dois jeitos. */
export type ScenarioDates = {
  /** A meta como foi digitada, em reais da época. */
  nominal: Projection;
  /** A meta com o poder de compra de hoje. */
  today: Projection;
};

export type Scenarios = {
  pessimistic: ScenarioDates;
  base: ScenarioDates;
  optimistic: ScenarioDates;
};

export type CurvePoint = {
  months: number;
  /** `AAAA-MM`. */
  month: string;
  /** Em reais da época. */
  low: number;
  base: number;
  high: number;
  /** Em reais de hoje. */
  low_today: number;
  base_today: number;
  high_today: number;
};

export type Curve = {
  measure: "value" | "income_average" | "income_floor";
  points: CurvePoint[];
};

/** A capacidade de renda da carteira de hoje nas duas bases (meta de renda), pela conta das estratégias. */
export type IncomeCapacity = ServerIncomeCapacity;

/**
 * Quando o recebido nos 12 meses chega à meta só com os ativos de hoje, sem
 * aporte: os meses fechados de verdade e, depois, o calendário das cotas de
 * hoje. `AAAA-MM`; `null` quando, nessa base, os ativos de hoje não cobrem a meta.
 */
export type ReceivedEta = { month: string | null; month_12m: string | null };

export type Objective = {
  id: string;
  kind: ObjectiveKind;
  asset_class: AssetClass | null;
  target: number;
  /** Só na meta de renda. */
  income_mode: IncomeMode | null;
  premises: ObjectivePremises;
  current: number;
  /** De 0 a 100 (a meta de renda pode passar de 100). */
  percent: number;
  /** Só na meta de renda: o número vem do recebido ou da estimativa. */
  basis: "received" | "estimate" | null;
  /** O prazo desejado, `AAAA-MM`. */
  target_date: string | null;
  /**
   * Quanto falta, em reais de hoje (por mês na meta de renda): a meta menos o
   * ponto de partida da projeção; na renda, a meta menos o recebido nos 12
   * meses fechados (decisão do dono, 2026-12-04). Zero quando passou da meta
   * e no concluído.
   */
  missing: number;
  /** Só na meta de renda, no modo dela: o recebido nos 12 meses fechados (`null` no piso sem nada recebido). */
  income_received_closed: number | null;
  /** Só na meta de renda concluída: o recebido no modo dela no dia da conquista. */
  received_at_achievement?: number | null;
  /**
   * Só na meta de renda ativa: a previsão pelos ativos de hoje, pela média de
   * até 5 anos e pelos 12 meses (o capital e o aporte saem dela). `null` no
   * concluído e fora da meta de renda.
   */
  income_capacity: IncomeCapacity | null;
  /** Só na meta de renda ativa com o recebido abaixo da meta: quando o recebido chega lá só com os ativos de hoje. */
  received_eta?: ReceivedEta | null;
  status: "active" | "achieved";
  achieved_at: string | null;
  created_at: string;
  /** `null` num objetivo concluído. */
  assumptions: Assumptions | null;
  /** O cenário base, meta em reais da época. */
  projection: Projection;
  scenarios: Scenarios | null;
  curve: Curve | null;
  /** O caminho escolhido em Planejar › Estratégias (frente C): vem selecionado no Aportar. Ausente = nenhum. */
  strategy?: StoredStrategy | null;
};

export type ObjectivesDefaults = {
  /** O aporte médio da carteira: o dinheiro novo dos últimos 12 meses (o mesmo dos objetivos). */
  monthly_contribution: number;
  real_return_percent: number;
  return_source: ReturnSource;
  inflation_percent: number;
  inflation_source: InflationSource;
  /** Os anos do Focus na média da inflação. */
  inflation_years: [number, number] | null;
  /** O ano do Focus de onde veio o CDI da rentabilidade (`cdi_focus`). */
  cdi_year: number | null;
  reinvest_income: boolean;
  income_growth_percent: number;
  /** O rendimento líquido da carteira de hoje. */
  income_yield_percent: number;
  scenario_spread_percent: number;
  /** A pesquisa do Focus que está no banco; `null` sem Focus. */
  focus: { survey_date: string; fetched_at: string | null } | null;
};

export type ObjectivesResponse = {
  defaults: ObjectivesDefaults;
  objectives: Objective[];
};

type PremiseFields = {
  monthly_contribution?: number;
  real_return?: number;
  inflation?: number;
  reinvest_income?: boolean;
  income_growth?: number;
  income_yield?: number;
  scenario_spread?: number;
};

export type CreateObjectiveRequest = PremiseFields & {
  kind: ObjectiveKind;
  asset_class?: AssetClass;
  target: number;
  income_mode?: IncomeMode;
  /** `AAAA-MM`, depois do mês de hoje. */
  target_date?: string;
};

/** `null` apaga a premissa (volta ao padrão). */
export type UpdateObjectiveRequest = {
  target?: number;
  income_mode?: IncomeMode | null;
  monthly_contribution?: number | null;
  real_return?: number | null;
  inflation?: number | null;
  reinvest_income?: boolean | null;
  income_growth?: number | null;
  income_yield?: number | null;
  scenario_spread?: number | null;
  /** `AAAA-MM`; `null` tira o prazo. */
  target_date?: string | null;
};

export type ImpactItem = { asset_class: AssetClass; value: number };

export type ImpactEntry = {
  id: string;
  kind: ObjectiveKind;
  asset_class: AssetClass | null;
  target: number;
  current: number;
  /** O valor com este aporte. */
  after: number;
  percent_before: number;
  percent_after: number;
  assumptions: Assumptions;
  /** A data (cenário base, meta em reais da época) contada a partir do valor com este aporte. */
  projection: Projection;
  /** A mesma data com a meta em reais de hoje (a do título). */
  projection_today: Projection;
};

export type ImpactResponse = { objectives: ImpactEntry[] };

// Espelho de `GET /objectives/{id}/need` (docs/api.md; método em docs/projecao.md,
// "Quanto falta e o aporte para o prazo").

/** Por que não há aporte que chegue ao prazo. */
export type NoContribution = "no_yield" | "uncovered_month" | "out_of_reach";

/** O aporte por mês para o prazo, ou o motivo de não haver. */
export type Required = {
  /** Reais de hoje por mês; `null` com `reason`. Zero: chega sem aporte novo. */
  amount: number | null;
  /** O aporte das premissas já basta para o prazo. */
  already_enough: boolean;
  reason: NoContribution | null;
};

export type RequiredPair = { today: Required; nominal: Required };

export type SensitivityRow = {
  /** % ao ano: a rentabilidade real (patrimônio, classe) ou o rendimento do dinheiro novo (renda). */
  rate_percent: number;
  premise: boolean;
  /** `null` sem prazo. */
  required_contribution: Required | null;
  /** Com o aporte das premissas, cenário base, reais de hoje. */
  eta: Projection;
  /** Só na renda: o capital à vista para a meta a esse rendimento. */
  capital: number | null;
};

export type ContributionRow = {
  factor: number;
  monthly_contribution: number;
  /** Cenário base, reais de hoje. */
  eta: Projection;
};

export type NeedResponse = {
  objective_id: string;
  measure: Curve["measure"];
  /** O prazo da conta, `AAAA-MM`: o da consulta, senão o guardado. */
  deadline: string | null;
  deadline_source: "query" | "saved" | null;
  saved_deadline: string | null;
  /** O prazo guardado é o mês de hoje ou já passou. */
  deadline_passed: boolean;
  months: number | null;
  missing: number;
  /** Com prazo: a meta como número fixo, trazida a reais de hoje no mês do prazo. */
  target_nominal_today: number | null;
  missing_nominal: number | null;
  required_contribution: { pessimistic: RequiredPair; base: RequiredPair; optimistic: RequiredPair } | null;
  times_average: number | null;
  sensitivity: { lever: "real_return" | "income_yield"; rows: SensitivityRow[] };
  months_by_contribution: ContributionRow[];
  assumptions: Assumptions;
};
