import { http, HttpResponse, type HttpHandler } from "msw";
import type {
  ContributionRow,
  Curve,
  CurvePoint,
  IncomeCapacity,
  NeedResponse,
  Objective,
  Projection,
  Required,
  ScenarioDates,
  SensitivityRow,
} from "../api/objectivesTypes";
import { achievedObjective, defaultObjectivesResponse, noPremises, sampleAssumptions } from "../test/objectivesHandlers";
import { QUARTERLY, STOCKS_CALENDAR } from "../test/strategyFake";
import { reachedScenario } from "./demoScenario";
import { DEMO_MONTH, demoNewMoneyYield } from "./demoIncomeModel";

/*
 * Os objetivos da demonstração, com a curva e as datas saídas da MESMA conta,
 * como no servidor (docs/projecao.md, "Objetivos com projeção"): mês a mês em
 * reais de hoje, a curva em reais da época com a inflação, a data de cada
 * cenário no primeiro mês que chega à meta. Assim o ponto onde a linha do base
 * cruza a meta cai na data que o cartão escreve (antes, a curva e as datas
 * eram de exemplos diferentes e a meta aparecia abaixo do começo da curva).
 * Tudo FICTÍCIO.
 */

/** O mês de hoje da demonstração: o mesmo de Estratégias e do plano (demo/demoIncomeModel.ts). */
const [START_YEAR, START_MONTH] = DEMO_MONTH.split("-").map(Number) as [number, number];
const MAX_MONTHS = 1200;

type Simulation = {
  /** Valor (ou renda por mês) de hoje. */
  start: number;
  target: number;
  contribution: number;
  /** % ao ano acima da inflação: rentabilidade (valor) ou crescimento dos proventos (renda). */
  rate: number;
  inflation: number;
  spread: number;
  /** Renda: o rendimento do dinheiro novo, % ao ano (reinvestindo). Valor: `null`. */
  incomeYield: number | null;
  /**
   * Renda todo mês: o menor mês sobre a média de hoje. O dinheiro novo segue o
   * formato do ano da carteira, então o aporte sobe o menor mês nessa
   * proporção (a mesma conta de Estratégias). Na média e no valor, 1.
   */
  floorRatio?: number;
};

const monthlyRate = (yearly: number) => (1 + yearly / 100) ** (1 / 12) - 1;
const inflate = (sim: Simulation, months: number) => (1 + sim.inflation / 100) ** (months / 12);

/** Em reais de hoje, do mês 0 a `months`, num cenário (`shift` na taxa: −amplitude, 0, +amplitude). */
function simulate(sim: Simulation, shift: number, months: number): number[] {
  const rate = monthlyRate(sim.rate + shift);
  const out = [sim.start];
  let value = sim.start;
  for (let m = 1; m <= months; m++) {
    value =
      sim.incomeYield === null
        ? value * (1 + rate) + sim.contribution
        : value * (1 + rate) + (sim.contribution * (sim.floorRatio ?? 1) + value) * (sim.incomeYield / 100 / 12);
    out.push(value);
  }
  return out;
}

function monthLabel(months: number): string {
  const index = START_YEAR * 12 + (START_MONTH - 1) + months;
  return `${Math.floor(index / 12)}-${String((index % 12) + 1).padStart(2, "0")}`;
}

/** O primeiro mês que chega à meta, na leitura pedida. */
function eta(sim: Simulation, today: number[], basis: "nominal" | "today"): Projection {
  const months = today.findIndex((value, m) => (basis === "nominal" ? value * inflate(sim, m) : value) >= sim.target);
  if (months === 0) return { state: "reached", months: null, month: null, ceiling: null };
  if (months > 0) return { state: "eta", months, month: monthLabel(months), ceiling: null };
  return { state: "beyond", months: null, month: null, ceiling: null };
}

const monthsOf = (projection: Projection) => (projection.state === "eta" ? (projection.months ?? 0) : 0);

/** Meses de hoje (da demonstração) até `AAAA-MM`; `null` sem mês. */
function monthsUntil(month: string | null): number | null {
  const match = /^(\d{4})-(\d{2})$/.exec(month ?? "");
  if (!match) return null;
  return (Number(match[1]) - START_YEAR) * 12 + Number(match[2]) - START_MONTH;
}

/** As datas, a curva e o progresso de um objetivo em andamento, da mesma simulação. */
function projected(sim: Simulation, deadline: string | null): Pick<Objective, "projection" | "scenarios" | "curve" | "current" | "percent"> {
  const [low, base, high] = [-sim.spread, 0, sim.spread].map((shift) => simulate(sim, shift, MAX_MONTHS)) as [number[], number[], number[]];
  const dates = (series: number[]): ScenarioDates => ({ nominal: eta(sim, series, "nominal"), today: eta(sim, series, "today") });
  const scenarios = { pessimistic: dates(low), base: dates(base), optimistic: dates(high) };
  const furthest = Math.max(
    monthsOf(scenarios.base.nominal),
    monthsOf(scenarios.base.today),
    monthsOf(scenarios.pessimistic.nominal),
    monthsOf(scenarios.pessimistic.today),
    Math.max(monthsUntil(deadline) ?? 0, 0),
  );
  const horizon = furthest > 0 ? Math.min(Math.max(furthest + 12, 24), 600) : 240;
  const step = Math.max(Math.ceil(horizon / 120), 1);
  const months: number[] = [];
  for (let m = 0; m < horizon; m += step) months.push(m);
  months.push(horizon);
  const points: CurvePoint[] = months.map((m) => {
    const factor = inflate(sim, m);
    const at = (series: number[]) => series[m] ?? 0;
    return {
      months: m,
      month: monthLabel(m),
      low: at(low) * factor,
      base: at(base) * factor,
      high: at(high) * factor,
      low_today: at(low),
      base_today: at(base),
      high_today: at(high),
    };
  });
  const measure: Curve["measure"] = sim.incomeYield === null ? "value" : "income_floor";
  return {
    projection: scenarios.base.nominal,
    scenarios,
    curve: { measure, points },
    current: sim.start,
    percent: Math.round((sim.start / sim.target) * 10_000) / 100,
  };
}

const ceilCents = (value: number) => Math.ceil(Math.round(value * 1e6) / 1e4) / 100;

function demoObjective(id: string, sim: Simulation, overrides: Partial<Objective>): Objective {
  const deadline = overrides.target_date ?? null;
  return {
    id,
    kind: "net_worth",
    asset_class: null,
    target: sim.target,
    income_mode: null,
    premises: noPremises,
    basis: null,
    target_date: null,
    missing: ceilCents(Math.max(sim.target - sim.start, 0)),
    income_received_closed: null,
    income_capacity: null,
    status: "active",
    achieved_at: null,
    created_at: "2026-11-01T12:00:00Z",
    assumptions: { ...sampleAssumptions, monthly_contribution: sim.contribution, starting_value: sim.start },
    ...projected(sim, deadline),
    ...overrides,
  };
}

const COMMON = { inflation: 4.25, spread: 2 };

/** As contas da demonstração, por objetivo (as mesmas que geram a lista). */
const WORTH: Simulation = { ...COMMON, start: 250_000, target: 1_000_000, contribution: 2400, rate: 5.1, incomeYield: null };
const REITS: Simulation = { ...COMMON, start: 82_000, target: 200_000, contribution: 800, rate: 5.1, incomeYield: null };
/** A renda todo mês de partida, pela média de até 5 anos e pelos 12 meses (o menor mês de cada base). FICTÍCIA. */
const INCOME_START = 410.5;
const INCOME_START_12M = 431.03;
/** O cenário "meta já atingida": a renda da carteira grande de `reachedModel` (R$ 7.600 pela média contra R$ 7.000). */
const INCOME_REACHED: Simulation = { ...COMMON, start: 7600, target: 7000, contribution: 1000, rate: 0, incomeYield: 4 };
const incomeSimulation = () => (reachedScenario() ? INCOME_REACHED : income());
const SIMULATIONS: Record<string, () => Simulation> = { "o-1": () => WORTH, "o-fii": () => REITS, "g-1": incomeSimulation };

/** A renda de partida de cada mês na meta todo mês (o menor é o ponto de partida da curva). FICTÍCIA. */
const INCOME_MONTHS = [455.2, 410.5, 520.3, 470.8, 430.1, 560.4, 480.9, 445.6, 590.2, 500.7, 425.3, 620];

const average = (values: readonly number[]) => Math.round((values.reduce((sum, v) => sum + v, 0) / values.length) * 100) / 100;
const INCOME_MONTHS_12M = INCOME_MONTHS.map((v) => Math.round(v * 1.05 * 100) / 100);

/** A capacidade da meta de renda pela média de até 5 anos (o menor mês é o ponto de partida) e pelos 12 meses. FICTÍCIA. */
const INCOME_CAPACITY: IncomeCapacity = {
  monthly: average(INCOME_MONTHS),
  monthly_12m: average(INCOME_MONTHS_12M),
  floor: 410.5,
  floor_12m: Math.min(...INCOME_MONTHS_12M),
  floor_month: 2,
  months: INCOME_MONTHS,
  months_12m: INCOME_MONTHS_12M,
  covered_months: INCOME_MONTHS.filter((v) => v >= 500).length,
  missing: ceilCents(500 - 410.5),
  missing_12m: ceilCents(500 - Math.min(...INCOME_MONTHS_12M)),
  bases_diverge: false,
  stopped: ["XPTO3"],
  history_pending: [],
  insufficient_history: [],
  never_paid: [],
  no_data: [],
};

/** A meta de renda todo mês como Estratégias conta: a mesma carteira, a mesma renda de partida, a mesma meta e o mesmo aporte. */
const INCOME_FAKE = { id: "g-1", kind: "monthly_income", income_mode: "floor", target: 500, monthly_contribution: 600, saved_deadline: "2029-12" } as const;

/**
 * O rendimento do dinheiro novo da meta de renda: o do caminho pela meta na
 * carteira de Estratégias (o servidor faz igual, `new_money_yield`). Calcula
 * uma vez.
 */
const incomeYields = (() => {
  let cached: { average: number; recent: number } | null = null;
  return () => {
    cached ??= demoNewMoneyYield(INCOME_FAKE, { start: INCOME_START, start12: INCOME_START_12M, months: INCOME_MONTHS });
    return cached;
  };
})();

/** A conta da meta de renda: a partida, o aporte e o rendimento de Estratégias, com o menor mês sobre a média. */
function income(): Simulation {
  return {
    ...COMMON,
    start: INCOME_START,
    target: INCOME_FAKE.target,
    contribution: INCOME_FAKE.monthly_contribution,
    rate: 0,
    incomeYield: incomeYields().average,
    floorRatio: INCOME_START / (INCOME_MONTHS.reduce((sum, v) => sum + v, 0) / INCOME_MONTHS.length),
  };
}

/**
 * O que a carteira grande do cenário "meta já atingida" paga em cada mês, pelas
 * duas bases: ações, FIIs e ETFs de `reachedModel`, cada um no seu calendário.
 * FICTÍCIO.
 */
function reachedMonths(stocks: number, reits: number): number[] {
  return STOCKS_CALENDAR.map((weight, k) => Math.round((stocks * weight + reits / 12 + 1200 * (QUARTERLY[k] ?? 0)) * 100) / 100);
}

const REACHED_MONTHS = reachedMonths(45_000, 45_000);
const REACHED_MONTHS_12M = reachedMonths(37_800, 42_000);

/**
 * A meta de renda que a previsão já cobre pela média de até 5 anos, mas não
 * pelos 12 meses nem pelo recebido: faltam R$ 500,00 pelo recebido, e ele
 * passa da meta em mai/2027 só com os ativos de hoje. FICTÍCIA.
 */
function reachedIncomeObjective(): Objective {
  const capacity: IncomeCapacity = {
    monthly: average(REACHED_MONTHS),
    monthly_12m: average(REACHED_MONTHS_12M),
    floor: Math.min(...REACHED_MONTHS),
    floor_12m: Math.min(...REACHED_MONTHS_12M),
    floor_month: REACHED_MONTHS.indexOf(Math.min(...REACHED_MONTHS)) + 1,
    months: REACHED_MONTHS,
    months_12m: REACHED_MONTHS_12M,
    covered_months: REACHED_MONTHS.filter((v) => v >= 7000).length,
    missing: 0,
    missing_12m: ceilCents(7000 - average(REACHED_MONTHS_12M)),
    bases_diverge: true,
    stopped: [],
    history_pending: [],
    insufficient_history: ["NOVO11"],
    never_paid: ["ACUM11"],
    no_data: [],
  };
  return demoObjective("g-1", INCOME_REACHED, {
    kind: "monthly_income",
    income_mode: "average",
    basis: "received",
    target_date: "2030-12",
    current: 6500,
    percent: Math.round((6500 / 7000) * 10_000) / 100,
    income_received_closed: 6500,
    missing: 500,
    income_capacity: capacity,
    received_eta: { month: "2027-05", month_12m: "2027-09" },
    created_at: "2026-08-20T12:00:00Z",
    assumptions: {
      ...sampleAssumptions,
      monthly_contribution: 1000,
      starting_income: capacity.monthly,
      income_yield_source: "scenario",
      income_yield_percent: 4,
      starting_income_12m: capacity.monthly_12m,
      income_yield_12m_percent: 3.6,
    },
  });
}

/** Um degrau de renda já conquistado: a meta, as datas e o recebido do dia. FICTÍCIO. */
export function conqueredIncome(target: number, received: number): Objective {
  return achievedObjective({
    id: "g-0",
    kind: "monthly_income",
    asset_class: null,
    income_mode: "average",
    target,
    current: received,
    basis: "received",
    income_received_closed: received,
    received_at_achievement: received,
    created_at: "2025-06-10T12:00:00Z",
    achieved_at: "2026-08-03T12:00:00Z",
  });
}

/**
 * Patrimônio total (com prazo), valor em Fundos Imobiliários (sem prazo), dois
 * degraus de renda (um conquistado, o outro em andamento, o mesmo da Renda) e
 * um concluído por classe. No cenário "meta já atingida", o degrau em andamento
 * é o que a previsão cobre e o recebido ainda não.
 */
export function demoObjectives(): Objective[] {
  if (reachedScenario()) {
    const [worth, reits, , , achieved] = baseObjectives();
    return [worth, reits, reachedIncomeObjective(), conqueredIncome(5000, 5120), achieved].filter((o): o is Objective => o !== undefined);
  }
  return baseObjectives();
}

function baseObjectives(): Objective[] {
  return [
    demoObjective("o-1", WORTH, { target_date: "2034-12" }),
    // Livro curto: a média do dinheiro novo sai de 7 meses (o aviso da faixa).
    demoObjective("o-fii", REITS, {
      kind: "class_value",
      asset_class: "br_reits",
      assumptions: { ...sampleAssumptions, monthly_contribution: REITS.contribution, starting_value: REITS.start, contribution_months: 7 },
    }),
    demoObjective("g-1", income(), {
      kind: "monthly_income",
      income_mode: "floor",
      basis: "estimate",
      target_date: INCOME_FAKE.saved_deadline,
      income_received_closed: 402,
      missing: ceilCents(INCOME_FAKE.target - 402),
      income_capacity: INCOME_CAPACITY,
      assumptions: {
        ...sampleAssumptions,
        monthly_contribution: INCOME_FAKE.monthly_contribution,
        starting_income: INCOME_START,
        income_yield_source: "scenario",
        income_yield_percent: incomeYields().average,
        starting_income_12m: INCOME_START_12M,
        income_yield_12m_percent: incomeYields().recent,
      },
    }),
    conqueredIncome(250, 268.4),
    achievedObjective(),
  ];
}

export const demoObjectivesHandler: HttpHandler = http.get("/api/v1/objectives", () =>
  HttpResponse.json({ ...defaultObjectivesResponse, objectives: demoObjectives() }),
);

/** Chega à meta até o mês `months` com este aporte, neste cenário e nesta leitura. */
function arrives(sim: Simulation, contribution: number, shift: number, months: number, basis: "nominal" | "today"): boolean {
  const value = simulate({ ...sim, contribution }, shift, months)[months] ?? 0;
  return (basis === "nominal" ? value * inflate(sim, months) : value) >= sim.target * (1 - 1e-12);
}

/** O menor centavo que chega até o prazo (a mesma busca do servidor, `need.rs`). */
function requiredFor(sim: Simulation, shift: number, months: number, basis: "nominal" | "today"): Required {
  const done = (cents: number): Required => ({ amount: cents / 100, already_enough: cents / 100 <= sim.contribution, reason: null });
  if (arrives(sim, 0, shift, months, basis)) return done(0);
  let high = 100;
  while (!arrives(sim, high / 100, shift, months, basis)) {
    high *= 2;
    if (high > 1e17) return { amount: null, already_enough: false, reason: sim.incomeYield === 0 ? "no_yield" : "out_of_reach" };
  }
  let low = high / 2;
  while (high - low > 1) {
    const mid = Math.floor((low + high) / 2);
    if (arrives(sim, mid / 100, shift, months, basis)) high = mid;
    else low = mid;
  }
  return done(high);
}

const etaToday = (sim: Simulation): Projection => eta(sim, simulate(sim, 0, MAX_MONTHS), "today");

/** As linhas do "E se": os passos fixos e a premissa, sem repetir, do menor ao maior. */
function sensitivityRows(sim: Simulation, asked: number[], premise: number, months: number | null, missing: number): SensitivityRow[] {
  const income = sim.incomeYield !== null;
  const rates = [...new Set(asked)].sort((a, b) => a - b);
  return rates.map((rate) => {
    const other: Simulation = income ? { ...sim, incomeYield: rate } : { ...sim, rate };
    return {
      rate_percent: rate,
      premise: rate === premise,
      required_contribution: months === null ? null : requiredFor(other, 0, months, "today"),
      eta: etaToday(other),
      capital: income && rate > 0 ? ceilCents((12 * missing) / (rate / 100)) : null,
    };
  });
}

/** De onde vem o prazo da conta: o "só para ver", o guardado ou nenhum. */
function sourceOf(asked: string | null, deadline: string | null): NeedResponse["deadline_source"] {
  if (asked) return "query";
  return deadline ? "saved" : null;
}

/**
 * O "Para chegar no prazo" do cenário base em reais de hoje, o mesmo do
 * `/need` da demonstração: as referências de Carteira › Aportes saem daqui
 * para a demonstração dizer o mesmo nas duas telas. `null` sem prazo.
 */
export function demoBaseNeed(id: string): { deadline: string; required: Required } | null {
  const need = demoNeed(id, null);
  const required = need?.required_contribution?.base.today;
  return need?.deadline && required ? { deadline: need.deadline, required } : null;
}

/** O `/need` da demonstração, da mesma simulação da lista. */
function demoNeed(id: string, asked: string | null): NeedResponse | null {
  const sim = SIMULATIONS[id]?.();
  const objective = demoObjectives().find((o) => o.id === id);
  if (!sim || !objective?.assumptions) return null;
  const deadline = asked ?? objective.target_date;
  const left = monthsUntil(deadline);
  const months = left !== null && left > 0 ? left : null;
  const income = sim.incomeYield !== null;
  const pair = (shift: number, n: number) => ({ today: requiredFor(sim, shift, n, "today"), nominal: requiredFor(sim, shift, n, "nominal") });
  const required = months === null ? null : { pessimistic: pair(-sim.spread, months), base: pair(0, months), optimistic: pair(sim.spread, months) };
  const steps = income ? [4, 6, 8, 10, 12] : [0, 2, 4, 6, 8];
  const premise = income ? (sim.incomeYield ?? 0) : sim.rate;
  const missing = ceilCents(Math.max(sim.target - sim.start, 0));
  const rows = sensitivityRows(sim, [...steps, premise], premise, months, missing);
  const byContribution: ContributionRow[] = [0.5, 1, 1.5, 2].map((factor) => ({
    factor,
    monthly_contribution: sim.contribution * factor,
    eta: etaToday({ ...sim, contribution: sim.contribution * factor }),
  }));
  const targetNominalToday = months === null ? null : Math.round((sim.target / inflate(sim, months)) * 100) / 100;
  const baseAmount = required?.base.today.amount ?? null;
  return {
    objective_id: id,
    measure: income ? "income_floor" : "value",
    deadline: deadline ?? null,
    deadline_source: sourceOf(asked, deadline),
    saved_deadline: objective.target_date,
    deadline_passed: deadline !== null && months === null,
    months,
    missing,
    target_nominal_today: targetNominalToday,
    missing_nominal: targetNominalToday === null ? null : ceilCents(Math.max(targetNominalToday - sim.start, 0)),
    required_contribution: required,
    times_average: baseAmount !== null && sim.contribution > 0 ? Math.round((baseAmount / sim.contribution) * 100) / 100 : null,
    sensitivity: { lever: income ? "income_yield" : "real_return", rows },
    months_by_contribution: byContribution,
    assumptions: objective.assumptions,
  };
}

export const demoNeedHandler: HttpHandler = http.get("/api/v1/objectives/:id/need", ({ request, params }) => {
  const need = demoNeed(String(params.id), new URL(request.url).searchParams.get("deadline"));
  return need ? HttpResponse.json(need) : new HttpResponse(null, { status: 404 });
});
