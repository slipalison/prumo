import { http, HttpResponse, type HttpHandler } from "msw";
import type { Objective } from "../api/objectivesTypes";
import type { PathPlans } from "../api/strategy";
import type { StrategyChoice, StrategyClassShare } from "../api/strategyTypes";
import type { AssetClass, Plan } from "../api/types";
import { getDb, planAssetsOf } from "../test/handlers";
import { fakeStrategies, deadlineHandler } from "../test/strategyHandlers";
import { exampleModel, reachedModel, type FakeClass, type FakeModel, type FakeObjective } from "../test/strategyFake";
import { pathPlans, planWithStrategy } from "../test/strategyPlan";
import { defaultObjectivesResponse, sampleAssumptions } from "../test/objectivesHandlers";
import { demoObjectives } from "./demoObjectivesDesign";
import { demoBasketMembers } from "./demoBasket";
import { reachedScenario } from "./demoScenario";

/*
 * Planejar › Estratégias na demonstração: a conta de brinquedo dos testes
 * (test/strategyFake.ts) para cada objetivo em andamento da demonstração.
 * Meta, modo, aporte, prazo e recebido saem de `demoObjectives()`, e a
 * carteira é a mesma de Objetivos (R$ 250 mil, R$ 82 mil em FIIs): as duas
 * telas contam a mesma história (o prazo guardado, o que falta, a renda de
 * partida). No cenário "meta já atingida" (`?cenario=meta-atingida`), a renda
 * é a carteira grande que já paga a meta pela média. Tudo FICTÍCIO.
 */

/** A carteira de Objetivos por classe (o patrimônio de partida é R$ 250 mil; FIIs, R$ 82 mil). FICTÍCIA. */
const DEMO_VALUES: Partial<Record<AssetClass, number>> = { br_stocks: 80_000, br_reits: 82_000, intl_stocks: 40_000, fixed_income: 48_000 };

/** A carteira do exemplo levada aos valores de Objetivos: cada ativo cresce na proporção da classe. */
function demoPortfolio(model: FakeModel): FakeModel {
  const classes = model.classes.map((c) => {
    const value = DEMO_VALUES[c.asset_class] ?? c.value;
    const factor = c.value > 0 ? value / c.value : 1;
    return { ...c, value, assets: c.assets.map((a) => ({ ...a, value: Math.round(a.value * factor * 100) / 100 })) };
  });
  return { ...model, classes };
}

/** O que a carteira paga no menor mês, pela média ou pelos 12 meses (a mesma conta do fake). */
function floorIncome(classes: readonly FakeClass[], twelve: boolean): number {
  const months = Array.from({ length: 12 }, (_, k) =>
    classes.reduce((sum, c) => sum + c.value * (((twelve ? c.yield12 : c.yield) ?? 0) / 100) * (c.calendar[k] ?? 0), 0),
  );
  return Math.min(...months);
}

/** O formato do ano (12 pesos que somam 1) de uma lista de valores por mês. */
function shapeOf(months: readonly number[]): number[] | null {
  const total = months.reduce((sum, v) => sum + v, 0);
  return months.length === 12 && total > 0 ? months.map((v) => v / total) : null;
}

/**
 * A renda de partida de Objetivos: o calendário de cada classe que paga toma
 * o formato do ano de Objetivos (`income_capacity.months`), e os rendimentos
 * crescem ou encolhem na mesma proporção até o menor mês da conta dar a renda
 * de partida (`starting_income`, e `_12m` pelos 12 meses). Assim os 12 meses
 * de Estratégias são os de Objetivos, e a meta todo mês e a média contam a
 * mesma história nas duas telas.
 */
function withStartingIncome(model: FakeModel, objective: Objective): FakeModel {
  const start = objective.assumptions?.starting_income ?? null;
  const start12 = objective.assumptions?.starting_income_12m ?? start;
  const shape = shapeOf(objective.income_capacity?.months ?? []);
  if (!start || !shape) return model;
  const shaped = model.classes.map((c) => (c.yield ? { ...c, calendar: shape } : c));
  const base = floorIncome(shaped, false);
  const base12 = floorIncome(shaped, true);
  if (base <= 0 || base12 <= 0) return model;
  const k = start / base;
  const k12 = (start12 ?? start) / base12;
  const scale = (v: number | null, f: number) => (v === null ? null : Math.round(v * f * 10_000) / 10_000);
  return { ...model, classes: shaped.map((c) => ({ ...c, yield: scale(c.yield, k), yield12: scale(c.yield12, k12) })) };
}

/** O objetivo do fake com os números do objetivo da demonstração (meta, modo, aporte, premissas, prazo e recebido). */
function fakeObjectiveOf(objective: Objective): Partial<FakeObjective> {
  const assumptions = objective.assumptions ?? sampleAssumptions;
  return {
    id: objective.id,
    kind: objective.kind,
    income_mode: objective.income_mode,
    asset_class: objective.asset_class,
    target: objective.target,
    monthly_contribution: assumptions.monthly_contribution,
    real_return: assumptions.real_return_percent,
    inflation: assumptions.inflation_percent,
    saved_deadline: objective.target_date,
    received: objective.income_received_closed,
  };
}

/** O modelo com a cesta pelos critérios nas classes dele (demo/demoBasket.ts). */
function withBasket(model: FakeModel, classes: AssetClass[]): FakeModel {
  return { ...model, basket: demoBasketMembers(classes, model.objective.kind === "monthly_income") };
}

/** As classes da cesta de cada objetivo: as duas com régua; no objetivo de FIIs, só FIIs. */
const BASKET_OF: Record<string, AssetClass[]> = { "o-1": ["br_stocks", "br_reits"], "o-fii": ["br_reits"], "g-1": ["br_stocks", "br_reits"] };

function demoModel(objective: Objective): FakeModel {
  if (objective.kind === "monthly_income" && reachedScenario()) return reachedModel(fakeObjectiveOf(objective));
  const model = demoPortfolio(exampleModel(fakeObjectiveOf(objective)));
  const priced = objective.kind === "monthly_income" ? withStartingIncome(model, objective) : model;
  return withBasket(priced, BASKET_OF[objective.id] ?? ["br_stocks", "br_reits"]);
}

/** Um modelo por objetivo em andamento de valor ou renda (o conquistado e o de índice não têm caminhos). */
function demoModels(): FakeModel[] {
  return demoObjectives()
    .filter((o) => o.status === "active" && o.id in BASKET_OF)
    .map(demoModel);
}

const state = fakeStrategies(demoModels());

/** Os objetivos com o caminho escolhido em Estratégias (o Aportar o traz selecionado). */
function objectivesWithStrategy(): Objective[] {
  return demoObjectives().map((o) => {
    const model = state.models.get(o.id);
    if (!model) return o;
    const chosen = model.chosen;
    return {
      ...o,
      target_date: model.objective.saved_deadline,
      strategy: chosen ? { kind: chosen.kind, classes: chosen.kind === "balanced" ? [] : chosen.classes, objective_id: o.id } : null,
    };
  });
}

/** O plano da demonstração com o caminho: o direcionado vai só às classes escolhidas, e todos os objetivos ganham o antes e depois. */
export function demoPlanWithStrategy(base: Plan, strategy: StrategyChoice | undefined): Plan {
  const plan = planWithStrategy(base, strategy, planAssetsOf(getDb()), strategy ? demoObjectives() : []);
  return strategy ? plan : { ...plan, strategy: undefined, objective_effects: undefined };
}

/** O mesmo valor em cada caminho na demonstração (o painel do fim do plano no Aportar). */
export function demoPathPlans(base: Plan, mix: StrategyClassShare[] | null, basket: StrategyClassShare[] | null = null): PathPlans {
  return pathPlans(base, mix, planAssetsOf(getDb()), basket);
}

export const demoStrategiesHandlers: HttpHandler[] = [
  ...state.handlers,
  deadlineHandler(state),
  http.get("/api/v1/objectives", () => HttpResponse.json({ ...defaultObjectivesResponse, objectives: objectivesWithStrategy() })),
];
