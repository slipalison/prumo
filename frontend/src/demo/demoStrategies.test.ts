import { describe, expect, it } from "vitest";
import { strategyApi } from "../api/strategy";
import { fromServer } from "../api/strategyAdapter";
import { server } from "../test/server";
import { demoObjectives } from "./demoObjectivesDesign";
import { demoStrategiesHandlers } from "./demoStrategies";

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
