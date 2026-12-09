import { describe, expect, it } from "vitest";
import { objectivesApi } from "../api/objectives";
import { strategyApi } from "../api/strategy";
import { fromServer } from "../api/strategyAdapter";
import type { StrategyChoice } from "../api/strategyTypes";
import { CANDIDATE_SEEDS, payerOf } from "../test/basketFake";
import { samplePlan } from "../test/fixtures";
import { server } from "../test/server";
import { demoNeedHandler, demoObjectives } from "./demoObjectivesDesign";
import { demoPathPlans, demoPlanWithStrategy, demoStrategiesHandlers } from "./demoStrategies";

/*
 * Estratégias e Objetivos contam a mesma história na demonstração: o prazo
 * guardado, o que falta e a renda de partida saem do mesmo objetivo (antes, o
 * patrimônio dizia dez/2036 numa tela e dez/2034 na outra, e o objetivo de
 * FIIs, R$ 178.000,00 "em qualquer caminho"). FICTÍCIO.
 */

const objectiveOf = (id: string) => {
  const found = demoObjectives().find((o) => o.id === id);
  if (!found) throw new Error(`sem o objetivo ${id}`);
  return found;
};

async function strategies(id: string) {
  server.use(...demoStrategiesHandlers);
  return fromServer(await strategyApi.list(id, { deadline: null, mix: null, basket: null }));
}

describe("Estratégias da demonstração", () => {
  it("o prazo, o aporte e o que falta do patrimônio são os de Objetivos", async () => {
    const objective = objectiveOf("o-1");
    const data = await strategies("o-1");
    expect(data.saved_deadline).toBe(objective.target_date);
    expect(data.monthly_contribution).toBe(objective.assumptions?.monthly_contribution);
    expect(data.missing).toBe(objective.missing);
  });

  it("o objetivo de FIIs: falta o mesmo de Objetivos, e cada caminho pede um capital", async () => {
    const objective = objectiveOf("o-fii");
    const data = await strategies("o-fii");
    expect(data.missing).toBe(objective.target - (objective.current ?? 0));
    const capitals = new Set(data.strategies.filter((e) => e.gap === null).map((e) => e.capital));
    expect(capitals.size).toBeGreaterThan(1);
  });

  it("a renda: o modo, a meta, o aporte, o prazo, o recebido e a renda de partida de Objetivos", async () => {
    const objective = objectiveOf("g-1");
    const data = await strategies("g-1");
    expect(data.income_mode).toBe(objective.income_mode);
    expect(data.target).toBe(objective.target);
    expect(data.monthly_contribution).toBe(objective.assumptions?.monthly_contribution);
    expect(data.saved_deadline).toBe(objective.target_date);
    expect(data.received).toBe(objective.income_received_closed);
    // Meta todo mês: o que falta pela previsão é a meta menos o menor mês de partida.
    expect(data.missing).toBeCloseTo(objective.target - (objective.assumptions?.starting_income ?? 0), 1);
  });
});

/*
 * I11 da revisão do designer: o mesmo objetivo dá a mesma data e o mesmo
 * aporte em Objetivos, em Estratégias e no plano, e o plano e os caminhos só
 * põem a regra da renda em quem paga proventos. FICTÍCIO.
 */
describe("a demonstração conta a mesma conta nas três telas (I11)", () => {
  const entry = async (id: string, path: string) => {
    const found = (await strategies(id)).strategies.find((e) => e.id === path);
    if (!found) throw new Error(`sem o caminho ${path}`);
    return found;
  };

  it("patrimônio: a data de Objetivos é a de todo caminho, e o aporte até o prazo é o do /need", async () => {
    const objective = objectiveOf("o-1");
    const balanced = await entry("o-1", "balanced");
    expect(balanced.eta?.today).toEqual(objective.scenarios?.base.today);
    expect(balanced.eta?.nominal).toEqual(objective.scenarios?.base.nominal);
    server.use(demoNeedHandler);
    const need = await objectivesApi.need("o-1", null);
    expect(balanced.required_contribution).toBeCloseTo(need.required_contribution?.base.today.amount ?? -1, 2);
    expect(balanced.headline?.deadline_monthly).toBeCloseTo(need.required_contribution?.base.today.amount ?? -1, 2);
  });

  it("FIIs: a data de Objetivos é a do direcionado a FIIs (todo o aporte na classe)", async () => {
    const objective = objectiveOf("o-fii");
    expect((await entry("o-fii", "directed:br_reits")).eta?.today).toEqual(objective.scenarios?.base.today);
  });

  it("renda: o rendimento do dinheiro novo, a previsão e o aporte até o prazo de Objetivos são os do caminho pela meta", async () => {
    const objective = objectiveOf("g-1");
    const balanced = await entry("g-1", "balanced");
    expect(objective.assumptions?.income_yield_percent).toBe(balanced.net_yield_percent);
    expect(objective.assumptions?.income_yield_12m_percent).toBe(balanced.net_yield_12m_percent);
    expect(balanced.eta?.today).toEqual(objective.scenarios?.base.today);
    server.use(demoNeedHandler);
    const need = await objectivesApi.need("g-1", null);
    expect(balanced.required_contribution).toBeCloseTo(need.required_contribution?.base.today.amount ?? -1, 0);
  });

  it("o plano: o antes de cada objetivo é a data de Objetivos", () => {
    const plan = demoPlanWithStrategy(samplePlan(1000), { kind: "balanced", objective_id: "o-1" });
    for (const objective of demoObjectives().filter((o) => o.status === "active" && o.scenarios)) {
      const effect = plan.objective_effects?.find((e) => e.objective_id === objective.id);
      if (effect?.projection_before.today.state !== "eta") continue;
      expect(effect.projection_before.today).toEqual(objective.scenarios?.base.today);
    }
  });

  it("objetivo de renda: o direcionado a Renda Fixa não investe nem soma renda, e diz por quê", () => {
    const choice: StrategyChoice = { kind: "directed", classes: [{ asset_class: "fixed_income", share: 100 }], objective_id: "g-1" };
    const plan = demoPlanWithStrategy(samplePlan(1000), choice);
    expect(plan.invested).toBe(0);
    expect(plan.items).toEqual([]);
    expect(plan.notices).toContainEqual({ code: "class_blocked", asset_class: "fixed_income", amount: 1000, reason: "excluded" });
    expect(plan.income?.added_monthly ?? 0).toBe(0);
    // No patrimônio, o mesmo direcionado investe.
    expect(demoPlanWithStrategy(samplePlan(1000), { ...choice, objective_id: "o-1" }).invested).toBeGreaterThan(0);
  });

  it("objetivo de renda: o pela meta não põe nada em quem não paga, e o painel dos caminhos não soma renda da Renda Fixa", () => {
    const plan = demoPlanWithStrategy(samplePlan(1000), { kind: "balanced", objective_id: "g-1" });
    expect(plan.items.map((i) => i.asset_class)).not.toContain("crypto");
    expect(plan.notices).toContainEqual(expect.objectContaining({ code: "class_blocked", asset_class: "crypto", reason: "excluded" }));
    const paths = demoPathPlans(samplePlan(1000), { objective_id: "g-1" });
    const fixed = paths.paths.find((p) => p.strategy.kind === "directed" && p.strategy.classes[0]?.asset_class === "fixed_income");
    expect(fixed?.goal_effect.income_added).toBe(0);
    expect(fixed?.goal_effect.invested).toBe(0);
    // Sem objetivo de renda, a Renda Fixa recebe (e continua sem "renda a mais": não paga proventos).
    const free = demoPathPlans(samplePlan(1000), {}).paths.find((p) => p.strategy.kind === "directed" && p.strategy.classes[0]?.asset_class === "fixed_income");
    expect(free?.goal_effect.invested).toBeGreaterThan(0);
    expect(free?.goal_effect.income_added).toBe(0);
  });

  it("objetivo de renda: o Para estudar da cesta só lista quem paga, como a página Cesta", () => {
    const choice: StrategyChoice = {
      kind: "basket",
      classes: [
        { asset_class: "br_stocks", share: 50 },
        { asset_class: "br_reits", share: 50 },
      ],
      objective_id: "g-1",
    };
    const seeds = [...CANDIDATE_SEEDS.br_stocks, ...CANDIDATE_SEEDS.br_reits];
    const payer = (symbol: string) => {
      const seed = seeds.find((x) => x.symbol === symbol);
      return seed ? payerOf(seed) : null;
    };
    const study = demoPlanWithStrategy(samplePlan(1000), choice).study ?? [];
    expect(study.length).toBeGreaterThan(0);
    for (const member of study) expect(["pays", "young"]).toContain(payer(member.symbol));
  });
});
