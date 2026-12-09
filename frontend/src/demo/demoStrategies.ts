import { http, HttpResponse, type HttpHandler } from "msw";
import type { Objective } from "../api/objectivesTypes";
import type { PathPlans } from "../api/strategy";
import type { StrategyChoice, StrategyClassShare } from "../api/strategyTypes";
import type { AssetClass, Plan } from "../api/types";
import { getDb, planAssetsOf } from "../test/handlers";
import { fakeStrategies, deadlineHandler } from "../test/strategyHandlers";
import { exampleModel, reachedModel, type FakeModel } from "../test/strategyFake";
import { pathPlans, planWithStrategy } from "../test/strategyPlan";
import { defaultObjectivesResponse } from "../test/objectivesHandlers";
import { demoObjectives } from "./demoObjectivesDesign";
import { demoBasketMembers } from "./demoBasket";
import { reachedScenario } from "./demoScenario";

/*
 * Planejar › Estratégias na demonstração: a conta de brinquedo dos testes
 * (test/strategyFake.ts) para cada objetivo em andamento da demonstração, com
 * a meta e o aporte de cada um. O patrimônio total tem prazo guardado; o de
 * FIIs, não (o estado "sem prazo"); a renda, o do exemplo do § 4.0 ou, no
 * cenário "meta já atingida" (`?cenario=meta-atingida`), a carteira grande que
 * já paga a meta pela média. Tudo FICTÍCIO.
 */

/** O modelo com a cesta pelos critérios nas classes dele (demo/demoBasket.ts). */
function withBasket(model: FakeModel, classes: AssetClass[]): FakeModel {
  return { ...model, basket: demoBasketMembers(classes, model.objective.kind === "monthly_income") };
}

function demoModels(): FakeModel[] {
  return [
    withBasket(exampleModel({ id: "o-1", kind: "net_worth", income_mode: null, target: 1_000_000, monthly_contribution: 2400, saved_deadline: "2036-12" }), [
      "br_stocks",
      "br_reits",
    ]),
    withBasket(
      exampleModel({ id: "o-fii", kind: "class_value", income_mode: null, asset_class: "br_reits", target: 200_000, monthly_contribution: 800, saved_deadline: null }),
      ["br_reits"],
    ),
    reachedScenario()
      ? reachedModel()
      : withBasket(exampleModel({ id: "g-1", kind: "monthly_income", income_mode: "average", target: 500, monthly_contribution: 1500, saved_deadline: "2028-12" }), [
          "br_stocks",
          "br_reits",
        ]),
  ];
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
