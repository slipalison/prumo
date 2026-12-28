import { beforeEach, describe, expect, it } from "vitest";
import { api } from "../api/client";
import { classGaps, goalTitle, shareTitle, type ClassShare } from "../features/portfolio/portfolioStory";
import { getDb } from "../test/handlers";
import { server } from "../test/server";
import { demoGoalHandlers, GOAL_STATES, goalStateOf, type GoalState } from "./demoGoals";

beforeEach(() => {
  server.use(...demoGoalHandlers);
  window.location.hash = "";
});

/** As classes como o quadro as recebe, com o estado pedido no endereço. */
async function shares(state: GoalState): Promise<ClassShare[]> {
  window.location.hash = `#/carteira?metas=${state}`;
  const { classes } = await api.portfolio();
  return classes.map((one) => ({ assetClass: one.asset_class, current: one.current_percent, target: one.target_percent }));
}

describe("os estados do quadro da meta na demonstração", () => {
  it("o endereço pede um; o que não existe é ignorado", () => {
    expect(goalStateOf("#/carteira?metas=na-meta")).toBe("na-meta");
    expect(goalStateOf("#/carteira?metas=outro")).toBeUndefined();
    expect(goalStateOf("#/carteira")).toBeUndefined();
  });

  it.each<[GoalState, number, string]>([
    ["longe", 6, "Renda Fixa está 22,0 p.p. acima da meta; Ações Internacionais, 17,0 p.p. abaixo"],
    ["na-meta", 6, "Todas as classes estão na meta"],
    ["classe-vazia", 6, "Renda Fixa está 22,0 p.p. acima da meta; Ações Internacionais, 17,0 p.p. abaixo"],
    ["meta-zero", 6, "Renda Fixa está 22,0 p.p. acima da meta; Ações Internacionais, 17,0 p.p. abaixo"],
    ["sete-classes", 7, "Renda Fixa está 20,0 p.p. acima da meta; Ações Internacionais, 12,0 p.p. abaixo"],
    ["uma-classe", 1, "Todas as classes estão na meta"],
    ["tudo-numa-classe", 6, "Renda Fixa está 75,0 p.p. acima da meta; Ações Internacionais, 24,0 p.p. abaixo"],
  ])("%s", async (state, count, title) => {
    const classes = await shares(state);
    expect(classGaps(classes)).toHaveLength(count);
    expect(goalTitle(classes)).toBe(title);
  });

  it("sem metas e sem valor", async () => {
    const plain = await shares("sem-metas");
    expect(shareTitle(plain.map(({ assetClass, current }) => ({ assetClass, share: current })))).toBe("Renda Fixa é 47,0% da carteira");
    const empty = await shares("sem-valor");
    expect(empty.every((one) => one.current === 0)).toBe(true);
    expect(classGaps(empty)).toHaveLength(6);
  });

  it("as metas de cada estado somam 100%, e as fatias, a carteira inteira", async () => {
    for (const state of GOAL_STATES) {
      const classes = await shares(state);
      const sum = (key: "current" | "target") => classes.reduce((total, one) => total + one[key], 0);
      expect(sum("target"), state).toBeCloseTo(state === "sem-metas" ? 0 : 100, 6);
      expect(sum("current"), state).toBeCloseTo(state === "sem-valor" ? 0 : 100, 1);
    }
  });

  it("o estado entra uma vez: o que a pessoa muda depois fica", async () => {
    await shares("longe");
    getDb().assets.pop();
    const left = getDb().assets.length;
    await api.portfolio();
    expect(getDb().assets).toHaveLength(left);
  });
});
