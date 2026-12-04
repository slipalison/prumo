import { http, HttpResponse, type HttpHandler } from "msw";
import type { Curve, CurvePoint, Objective, Projection, ScenarioDates } from "../api/objectivesTypes";
import { achievedObjective, defaultObjectivesResponse, noPremises, sampleAssumptions } from "../test/objectivesHandlers";

/*
 * Os objetivos da demonstração, com a curva e as datas saídas da MESMA conta,
 * como no servidor (docs/projecao.md, "Objetivos com projeção"): mês a mês em
 * reais de hoje, a curva em reais da época com a inflação, a data de cada
 * cenário no primeiro mês que chega à meta. Assim o ponto onde a linha do base
 * cruza a meta cai na data que o cartão escreve (antes, a curva e as datas
 * eram de exemplos diferentes e a meta aparecia abaixo do começo da curva).
 * Tudo FICTÍCIO.
 */

/** O mês de hoje da demonstração. */
const START_YEAR = 2026;
const START_MONTH = 11;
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
        : value * (1 + rate) + (sim.contribution + value) * (sim.incomeYield / 100 / 12);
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

/** As datas, a curva e o progresso de um objetivo em andamento, da mesma simulação. */
function projected(sim: Simulation): Pick<Objective, "projection" | "scenarios" | "curve" | "current" | "percent"> {
  const [low, base, high] = [-sim.spread, 0, sim.spread].map((shift) => simulate(sim, shift, MAX_MONTHS)) as [number[], number[], number[]];
  const dates = (series: number[]): ScenarioDates => ({ nominal: eta(sim, series, "nominal"), today: eta(sim, series, "today") });
  const scenarios = { pessimistic: dates(low), base: dates(base), optimistic: dates(high) };
  const furthest = Math.max(monthsOf(scenarios.base.nominal), monthsOf(scenarios.base.today), monthsOf(scenarios.pessimistic.nominal));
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

function demoObjective(id: string, sim: Simulation, overrides: Partial<Objective>): Objective {
  return {
    id,
    kind: "net_worth",
    asset_class: null,
    target: sim.target,
    income_mode: null,
    premises: noPremises,
    basis: null,
    status: "active",
    achieved_at: null,
    created_at: "2026-11-01T12:00:00Z",
    assumptions: { ...sampleAssumptions, monthly_contribution: sim.contribution, starting_value: sim.start },
    ...projected(sim),
    ...overrides,
  };
}

const COMMON = { inflation: 4.25, spread: 2 };

/** Patrimônio total, valor em Fundos Imobiliários, a meta de renda (a mesma da Renda) e um concluído. */
export function demoObjectives(): Objective[] {
  return [
    demoObjective("o-1", { ...COMMON, start: 250_000, target: 1_000_000, contribution: 2400, rate: 5.1, incomeYield: null }, {}),
    demoObjective(
      "o-fii",
      { ...COMMON, start: 82_000, target: 200_000, contribution: 800, rate: 5.1, incomeYield: null },
      { kind: "class_value", asset_class: "br_reits" },
    ),
    demoObjective(
      "g-1",
      { ...COMMON, start: 410.5, target: 500, contribution: 600, rate: 0, incomeYield: 7.9 },
      {
        kind: "monthly_income",
        income_mode: "floor",
        basis: "estimate",
        assumptions: {
          ...sampleAssumptions,
          monthly_contribution: 600,
          starting_income: 410.5,
        },
      },
    ),
    achievedObjective(),
  ];
}

export const demoObjectivesHandler: HttpHandler = http.get("/api/v1/objectives", () =>
  HttpResponse.json({ ...defaultObjectivesResponse, objectives: demoObjectives() }),
);
