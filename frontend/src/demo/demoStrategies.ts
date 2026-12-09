import { http, HttpResponse, type HttpHandler } from "msw";
import type { Objective } from "../api/objectivesTypes";
import type { PathPlans } from "../api/strategy";
import type { StrategyChoice } from "../api/strategyTypes";
import type { AssetClass, Plan } from "../api/types";
import { getDb, planAssetsOf } from "../test/handlers";
import { fakeStrategies, deadlineHandler } from "../test/strategyHandlers";
import { reachedModel, type FakeModel, type FakeObjective } from "../test/strategyFake";
import { incomeObjective, pathPlans, planWithStrategy, type PathsBody } from "../test/strategyPlan";
import { defaultObjectivesResponse, sampleAssumptions } from "../test/objectivesHandlers";
import { demoObjectives } from "./demoObjectivesDesign";
import { demoBasketMembers } from "./demoBasket";
import { DEMO_MONTH, demoStrategyModel, type DemoIncomeStart } from "./demoIncomeModel";
import { reachedScenario } from "./demoScenario";

/*
 * Planejar › Estratégias na demonstração: a conta de brinquedo dos testes
 * (test/strategyFake.ts) para cada objetivo em andamento da demonstração.
 * Meta, modo, aporte, prazo e recebido saem de `demoObjectives()`, e a
 * carteira é a mesma de Objetivos (demo/demoIncomeModel.ts): as duas telas
 * contam a mesma história (o prazo guardado, o que falta, a renda de
 * partida, a data e o aporte para o prazo). No cenário "meta já atingida" (`?cenario=meta-atingida`), a renda
 * é a carteira grande que já paga a meta pela média. Tudo FICTÍCIO.
 */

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

/** A renda de partida do objetivo de renda de Objetivos (o menor mês, pelas duas bases, e o formato do ano). */
function incomeStartOf(objective: Objective): DemoIncomeStart | null {
  const start = objective.assumptions?.starting_income ?? null;
  const months = objective.income_capacity?.months ?? [];
  if (objective.kind !== "monthly_income" || !start || months.length !== 12) return null;
  return { start, start12: objective.assumptions?.starting_income_12m ?? null, months };
}

function demoModel(objective: Objective): FakeModel {
  if (objective.kind === "monthly_income" && reachedScenario()) return reachedModel(fakeObjectiveOf(objective));
  const model = demoStrategyModel(fakeObjectiveOf(objective), incomeStartOf(objective));
  return withBasket(model, BASKET_OF[objective.id] ?? ["br_stocks", "br_reits"]);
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

/**
 * O plano da demonstração com o caminho: o direcionado vai só às classes
 * escolhidas, quem não paga fica fora no objetivo de renda, e todos os
 * objetivos ganham o antes (a data de Objetivos) e o depois.
 */
export function demoPlanWithStrategy(base: Plan, strategy: StrategyChoice | undefined): Plan {
  const plan = planWithStrategy(base, strategy, planAssetsOf(getDb()), strategy ? demoObjectives() : [], DEMO_MONTH);
  return strategy ? plan : { ...plan, strategy: undefined, objective_effects: undefined };
}

/** O mesmo valor em cada caminho na demonstração (o painel do fim do plano no Aportar), com a regra de quem paga no objetivo de renda. */
export function demoPathPlans(base: Plan, body: Omit<PathsBody, "amount">): PathPlans {
  const income = incomeObjective(body.objective_id, demoObjectives());
  return pathPlans(base, body.mix ?? null, planAssetsOf(getDb()), body.basket ?? null, income);
}

export const demoStrategiesHandlers: HttpHandler[] = [
  ...state.handlers,
  deadlineHandler(state),
  http.get("/api/v1/objectives", () => HttpResponse.json({ ...defaultObjectivesResponse, objectives: objectivesWithStrategy() })),
];
