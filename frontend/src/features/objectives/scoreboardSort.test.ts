import { describe, expect, it } from "vitest";
import { sampleIncomeObjective, sampleNeed, sampleObjective } from "../../test/objectivesHandlers";
import { inScoreboardOrder } from "./scoreboardSort";
import { deadlineAmount, whenMonths } from "./scoreboardStory";

/* Os números que ordenam o placar (inventário 18). FICTÍCIO. */

describe("placar: o número de cada coluna", () => {
  it("Quando chega conta os meses até a data escrita; já chegou vale zero; sem data é nulo", () => {
    expect(whenMonths(sampleObjective({ scenarios: null, projection: { state: "eta", months: 52, month: "2031-03", ceiling: null } }), "2026-12")).toBe(51);
    expect(whenMonths(sampleObjective({ scenarios: null, projection: { state: "reached", months: null, month: null, ceiling: null } }), "2026-12")).toBe(0);
    expect(whenMonths(sampleObjective({ scenarios: null, projection: { state: "unreachable", months: null, month: null, ceiling: null } }), "2026-12")).toBeNull();
  });

  it("Para o prazo: o aporte do base; sem prazo, calculando ou sem conta, nulo", () => {
    const withDeadline = sampleObjective({ target_date: "2034-12" });
    const amount = (value: number | null) => ({ amount: value, already_enough: false, reason: null });
    const scenario = (today: number) => ({ today: amount(today), nominal: amount(today) });
    const need = (today: number) => ({
      data: sampleNeed({ required_contribution: { pessimistic: scenario(today), base: scenario(today), optimistic: scenario(today) } }),
      failed: false,
    });
    expect(deadlineAmount(withDeadline, need(1_000))).toBe(1_000);
    expect(deadlineAmount(withDeadline, need(-50))).toBe(0);
    expect(deadlineAmount(withDeadline, { data: undefined, failed: false })).toBeNull();
    expect(deadlineAmount(withDeadline, { data: undefined, failed: true })).toBeNull();
    expect(deadlineAmount(sampleObjective({ target_date: null }), need(1_000))).toBeNull();
    expect(deadlineAmount(sampleIncomeObjective({ target_date: null }), need(1_000))).toBeNull();
  });
});

describe("placar: lista que segue a ordem dele", () => {
  const items = [{ id: "a" }, { id: "b" }, { id: "c" }, { id: "x" }];
  const rank = (id: string) => ({ c: 0, a: 1, b: 2 })[id] ?? 3;

  it("segue a posição do placar; o que ele não conhece vai para o fim", () => {
    expect(inScoreboardOrder(items, rank, null).map((i) => i.id)).toEqual(["c", "a", "b", "x"]);
  });

  it("o objetivo deste aporte fica fixo no topo, os outros na ordem do placar", () => {
    expect(inScoreboardOrder(items, rank, "b").map((i) => i.id)).toEqual(["b", "c", "a", "x"]);
  });
});
