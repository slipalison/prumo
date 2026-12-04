import { http, HttpResponse, type HttpHandler } from "msw";
import type {
  Assumptions,
  CreateObjectiveRequest,
  IncomeCapacity,
  Curve,
  ImpactEntry,
  NeedResponse,
  Objective,
  ObjectivePremises,
  ObjectivesDefaults,
  ObjectivesResponse,
  Projection,
  Required,
  Scenarios,
  UpdateObjectiveRequest,
} from "../api/objectivesTypes";

export const sampleAssumptions: Assumptions = {
  monthly_contribution: 2400,
  contribution_source: "ledger",
  contribution_months: 12,
  real_return_percent: 5.1,
  return_source: "performance",
  inflation_percent: 4.25,
  inflation_source: "focus",
  reinvest_income: true,
  reinvest_source: "default",
  income_growth_percent: 0,
  income_growth_source: "default",
  income_yield_percent: 7.9,
  income_yield_source: "measured",
  scenario_spread_percent: 2,
  spread_source: "default",
  starting_value: 250_000,
  starting_income: 1_645.83,
  starting_income_12m: null,
  income_yield_12m_percent: null,
};

/** A capacidade FICTÍCIA da meta de renda: R$ 1.645,83 pela média de até 5 anos, R$ 1.700,00 pelos 12 meses. */
export function sampleIncomeCapacity(overrides: Partial<IncomeCapacity> = {}): IncomeCapacity {
  const months = [1500, 1400, 1700, 1800, 1600, 1500, 1400, 1900, 1700, 1600, 1800, 1850];
  return {
    monthly: 1_645.83,
    monthly_12m: 1_700,
    floor: 1_400,
    floor_12m: 1_450,
    floor_month: 2,
    months,
    months_12m: months.map((v) => v + 50),
    covered_months: 0,
    missing: 1_354.17,
    missing_12m: 1_300,
    bases_diverge: false,
    stopped: [],
    history_pending: [],
    insufficient_history: [],
    never_paid: [],
    no_data: [],
    ...overrides,
  };
}

export const noPremises: ObjectivePremises = {
  monthly_contribution: null,
  real_return: null,
  inflation: null,
  reinvest_income: null,
  income_growth: null,
  income_yield: null,
  scenario_spread: null,
};

export const sampleScenarios: Scenarios = {
  pessimistic: { nominal: { state: "eta", months: 70, month: "2032-09", ceiling: null }, today: { state: "eta", months: 96, month: "2034-11", ceiling: null } },
  base: { nominal: { state: "eta", months: 52, month: "2031-03", ceiling: null }, today: { state: "eta", months: 66, month: "2032-05", ceiling: null } },
  optimistic: { nominal: { state: "eta", months: 40, month: "2030-03", ceiling: null }, today: { state: "eta", months: 50, month: "2031-01", ceiling: null } },
};

/** Uma curva FICTÍCIA de 82 meses, de 12 em 12 (e o último). */
export function sampleCurve(start = 250_000, measure: Curve["measure"] = "value"): Curve {
  const months = [0, 12, 24, 36, 48, 60, 72, 82];
  return {
    measure,
    points: months.map((m) => {
      const month = new Date(Date.UTC(2026, 10 + m, 1)).toISOString().slice(0, 7);
      const base = start * (1 + m / 50);
      const inflate = 1.0425 ** (m / 12);
      const low = base * 0.98 ** (m / 12);
      const high = base * 1.02 ** (m / 12);
      return {
        months: m,
        month,
        low: low * inflate,
        base: base * inflate,
        high: high * inflate,
        low_today: low,
        base_today: base,
        high_today: high,
      };
    }),
  };
}

/** Objetivo FICTÍCIO em andamento: patrimônio total, aporte do livro, rentabilidade do Desempenho. */
export function sampleObjective(overrides: Partial<Objective> = {}): Objective {
  return {
    id: "o-1",
    kind: "net_worth",
    asset_class: null,
    target: 1_000_000,
    income_mode: null,
    premises: noPremises,
    current: 250_000,
    percent: 25,
    basis: null,
    target_date: null,
    missing: 750_000,
    income_received_closed: null,
    income_capacity: null,
    status: "active",
    achieved_at: null,
    created_at: "2026-11-01T12:00:00Z",
    assumptions: sampleAssumptions,
    projection: { state: "eta", months: 52, month: "2031-03", ceiling: null },
    scenarios: sampleScenarios,
    curve: sampleCurve(),
    ...overrides,
  };
}

/** A meta de renda FICTÍCIA: R$ 3.000 por mês, pela estimativa. */
export function sampleIncomeObjective(overrides: Partial<Objective> = {}): Objective {
  return sampleObjective({
    id: "o-renda",
    kind: "monthly_income",
    target: 3000,
    income_mode: "average",
    current: 1_645.83,
    percent: 54.86,
    basis: "estimate",
    missing: 1_598,
    income_received_closed: 1_402,
    income_capacity: sampleIncomeCapacity(),
    assumptions: { ...sampleAssumptions, income_yield_source: "scenario", starting_income_12m: 1_700, income_yield_12m_percent: 8.2 },
    curve: sampleCurve(1_645.83, "income_average"),
    ...overrides,
  });
}

export function achievedObjective(overrides: Partial<Objective> = {}): Objective {
  return sampleObjective({
    id: "o-done",
    kind: "class_value",
    asset_class: "br_reits",
    target: 50_000,
    current: 61_000,
    percent: 100,
    missing: 0,
    status: "achieved",
    achieved_at: "2026-10-15T15:00:00Z",
    assumptions: null,
    projection: { state: "reached", months: null, month: null, ceiling: null },
    scenarios: null,
    curve: null,
    ...overrides,
  });
}

export function sampleImpact(overrides: Partial<ImpactEntry> = {}): ImpactEntry {
  return {
    id: "o-1",
    kind: "net_worth",
    asset_class: null,
    target: 1_000_000,
    current: 250_000,
    after: 256_000,
    percent_before: 25,
    percent_after: 25.6,
    assumptions: sampleAssumptions,
    projection: { state: "eta", months: 51, month: "2031-02", ceiling: null },
    projection_today: { state: "eta", months: 64, month: "2032-03", ceiling: null },
    ...overrides,
  };
}

/** A data FICTÍCIA de um mês, contada a partir de dez/2026. */
export function etaAt(month: string): Projection {
  const [year, m] = month.split("-").map(Number);
  return { state: "eta", months: ((year ?? 2026) - 2026) * 12 + (m ?? 12) - 12, month, ceiling: null };
}

const required = (amount: number | null, alreadyEnough = false): Required => ({
  amount,
  already_enough: alreadyEnough,
  reason: amount === null ? "out_of_reach" : null,
});

/**
 * O `/need` FICTÍCIO de um patrimônio de R$ 250 mil → R$ 1 mi com prazo em
 * dez/2034 (os números do desenho em telas-f1 § 1, de ilustração).
 */
export function sampleNeed(overrides: Partial<NeedResponse> = {}): NeedResponse {
  return {
    objective_id: "o-1",
    measure: "value",
    deadline: "2034-12",
    deadline_source: "saved",
    saved_deadline: "2034-12",
    deadline_passed: false,
    months: 96,
    missing: 750_000,
    target_nominal_today: 759_411.56,
    missing_nominal: 509_411.56,
    required_contribution: {
      pessimistic: { today: required(6_269.2), nominal: required(4_011.08) },
      base: { today: required(5_335.64), nominal: required(3_290.93) },
      optimistic: { today: required(4_447.72), nominal: required(2_610.4) },
    },
    times_average: 2.22,
    sensitivity: {
      lever: "real_return",
      rows: [
        { rate_percent: 0, premise: false, required_contribution: required(7_812.5), eta: etaAt("2053-01"), capital: null },
        { rate_percent: 2, premise: false, required_contribution: required(6_803.06), eta: etaAt("2045-06"), capital: null },
        { rate_percent: 4, premise: false, required_contribution: required(5_843.29), eta: etaAt("2041-06"), capital: null },
        { rate_percent: 5.1, premise: true, required_contribution: required(5_335.64), eta: etaAt("2039-12"), capital: null },
        { rate_percent: 6, premise: false, required_contribution: required(4_930.58), eta: etaAt("2038-12"), capital: null },
        { rate_percent: 8, premise: false, required_contribution: required(4_062.37), eta: etaAt("2037-04"), capital: null },
      ],
    },
    months_by_contribution: [
      { factor: 0.5, monthly_contribution: 1_200, eta: etaAt("2044-07") },
      { factor: 1, monthly_contribution: 2_400, eta: etaAt("2039-12") },
      { factor: 1.5, monthly_contribution: 3_600, eta: etaAt("2037-04") },
      { factor: 2, monthly_contribution: 4_800, eta: etaAt("2035-08") },
    ],
    assumptions: sampleAssumptions,
    ...overrides,
  };
}

/** O `/need` FICTÍCIO sem prazo: só o que não depende dele. */
export function needWithoutDeadline(base: NeedResponse = sampleNeed()): NeedResponse {
  return {
    ...base,
    deadline: null,
    deadline_source: null,
    saved_deadline: null,
    months: null,
    target_nominal_today: null,
    missing_nominal: null,
    required_contribution: null,
    times_average: null,
    sensitivity: { ...base.sensitivity, rows: base.sensitivity.rows.map((row) => ({ ...row, required_contribution: null })) },
  };
}

export const sampleDefaults: ObjectivesDefaults = {
  monthly_contribution: 1500,
  real_return_percent: 5.1,
  return_source: "performance",
  inflation_percent: 4.25,
  inflation_source: "focus",
  inflation_years: [2027, 2030],
  cdi_year: null,
  reinvest_income: true,
  income_growth_percent: 0,
  income_yield_percent: 7.9,
  scenario_spread_percent: 2,
  focus: { survey_date: "2026-11-19", fetched_at: "2026-11-27T09:00:00Z" },
};

export const defaultObjectivesResponse: ObjectivesResponse = {
  defaults: sampleDefaults,
  objectives: [],
};

/** O padrão das outras telas: nenhum objetivo, então o Aportar não mostra o cartão. */
export const objectivesHandlers = [
  http.get("/api/v1/objectives", () => HttpResponse.json(defaultObjectivesResponse)),
  http.post("/api/v1/objectives/impact", () => HttpResponse.json({ objectives: [] })),
];

export type FakeObjectives = {
  handlers: HttpHandler[];
  list: Objective[];
  requests: Array<{ method: string; path: string; body: unknown }>;
  /** Cada consulta do `/need`: o objetivo e o prazo pedido (`null` = o guardado). */
  needs: Array<{ id: string; deadline: string | null }>;
};

/**
 * O `/need` padrão do objetivo em memória: com prazo (o pedido, senão o
 * guardado), o da amostra com o mês trocado; sem prazo, só o que não depende
 * dele.
 */
function defaultNeed(objective: Objective | undefined, asked: string | null): NeedResponse {
  const deadline = asked ?? objective?.target_date ?? null;
  const base = sampleNeed({ objective_id: objective?.id ?? "o-1", saved_deadline: objective?.target_date ?? null });
  if (!deadline) return needWithoutDeadline(base);
  return { ...base, deadline, deadline_source: asked ? "query" : "saved" };
}

type PremiseKey = keyof ObjectivePremises;
const PREMISE_KEYS: PremiseKey[] = [
  "monthly_contribution",
  "real_return",
  "inflation",
  "reinvest_income",
  "income_growth",
  "income_yield",
  "scenario_spread",
];

/**
 * Objetivos em memória, no formato do servidor: criar, trocar e apagar mexem
 * na lista, e `impact` devolve o que o teste pôs em `impact`.
 */
export function fakeObjectives(
  initial: Objective[],
  impact: ImpactEntry[] = [],
  need: (objective: Objective | undefined, deadline: string | null) => NeedResponse = defaultNeed,
): FakeObjectives {
  const state: FakeObjectives = { handlers: [], list: [...initial], requests: [], needs: [] };
  const track = (method: string, path: string, body: unknown) => state.requests.push({ method, path, body });

  state.handlers = [
    http.get("/api/v1/objectives", () => HttpResponse.json({ ...defaultObjectivesResponse, objectives: state.list })),
    http.post("/api/v1/objectives", async ({ request }) => {
      const body = (await request.json()) as CreateObjectiveRequest;
      track("POST", "/api/v1/objectives", body);
      const premises = { ...noPremises };
      for (const key of PREMISE_KEYS) {
        const value = body[key];
        if (value !== undefined) (premises as Record<PremiseKey, unknown>)[key] = value;
      }
      const created = sampleObjective({
        id: `o-new-${state.list.length + 1}`,
        kind: body.kind,
        asset_class: body.asset_class ?? null,
        target: body.target,
        income_mode: body.kind === "monthly_income" ? (body.income_mode ?? "average") : null,
        target_date: body.target_date ?? null,
        premises,
        current: 0,
        percent: 0,
      });
      state.list.push(created);
      return HttpResponse.json(created, { status: 201 });
    }),
    http.patch("/api/v1/objectives/:id", async ({ request, params }) => {
      const body = (await request.json()) as UpdateObjectiveRequest;
      track("PATCH", `/api/v1/objectives/${String(params.id)}`, body);
      const index = state.list.findIndex((o) => o.id === params.id);
      const current = state.list[index];
      if (!current) return new HttpResponse(null, { status: 404 });
      const premises = { ...current.premises };
      for (const key of PREMISE_KEYS) {
        const value = body[key];
        if (value !== undefined) (premises as Record<PremiseKey, unknown>)[key] = value;
      }
      const next: Objective = {
        ...current,
        target: body.target ?? current.target,
        income_mode: body.income_mode === undefined ? current.income_mode : (body.income_mode ?? "average"),
        target_date: body.target_date === undefined ? current.target_date : body.target_date,
        premises,
      };
      state.list[index] = next;
      return HttpResponse.json(next);
    }),
    http.delete("/api/v1/objectives/:id", ({ params }) => {
      track("DELETE", `/api/v1/objectives/${String(params.id)}`, undefined);
      state.list = state.list.filter((o) => o.id !== params.id);
      return new HttpResponse(null, { status: 204 });
    }),
    http.post("/api/v1/objectives/impact", async ({ request }) => {
      track("POST", "/api/v1/objectives/impact", await request.json());
      return HttpResponse.json({ objectives: impact });
    }),
    http.get("/api/v1/objectives/:id/need", ({ request, params }) => {
      const deadline = new URL(request.url).searchParams.get("deadline");
      const id = String(params.id);
      state.needs.push({ id, deadline });
      const objective = state.list.find((o) => o.id === id);
      if (!objective) return new HttpResponse(null, { status: 404 });
      return HttpResponse.json(need(objective, deadline));
    }),
  ];
  return state;
}
