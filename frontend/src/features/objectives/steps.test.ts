import { describe, expect, it } from "vitest";
import { createMoney } from "../../lib/money";
import { achievedObjective, sampleIncomeObjective, sampleObjective } from "../../test/objectivesHandlers";
import { conquestRows, monthsBetween, nextStep, orderedActive, orderedConquests, stepKind, stepLabel, tookText } from "./steps";

const money = createMoney(false);
const nb = (text: string) => text.replaceAll(" ", " ");

describe("degraus e conquistas", () => {
  const small = sampleIncomeObjective({ id: "a", target: 500, status: "achieved", achieved_at: "2026-10-15T15:00:00Z", created_at: "2026-01-20T12:00:00Z" });
  const middle = sampleIncomeObjective({ id: "b", target: 1_000, missing: 300 });
  const big = sampleIncomeObjective({ id: "c", target: 2_000, missing: 1_300 });
  const worth = sampleObjective({ id: "w" });
  const all = [big, worth, small, middle];

  it("o tipo junta a classe; o degrau conta todos do mesmo tipo, do menor para o maior", () => {
    expect(stepKind(worth)).toBe("net_worth:");
    expect(stepKind(achievedObjective())).toBe("class_value:br_reits");
    expect(stepLabel(middle, all)).toBe("Degrau 2 de 3");
    expect(stepLabel(big, all)).toBe("Degrau 3 de 3");
    expect(stepLabel(worth, all)).toBeNull();
  });

  it("em andamento: os do mesmo tipo juntos e em ordem de valor; as conquistas, a mais recente primeiro", () => {
    expect(orderedActive(all).map((o) => o.id)).toEqual(["b", "c", "w"]);
    const older = achievedObjective({ id: "old", achieved_at: "2025-01-01T00:00:00Z" });
    const undated = achievedObjective({ id: "none", achieved_at: null });
    expect(orderedConquests([older, small, undated, middle]).map((o) => o.id)).toEqual(["a", "old", "none"]);
  });

  it("o próximo degrau é o menor em andamento acima deste", () => {
    expect(nextStep(small, all)?.id).toBe("b");
    expect(nextStep(big, all)).toBeNull();
  });

  it("quanto tempo levou, em meses inteiros", () => {
    expect(monthsBetween("2026-01-20T12:00:00Z", "2026-10-15T15:00:00Z")).toBe(8);
    expect(monthsBetween("2026-01-10T12:00:00Z", "2026-10-15T15:00:00Z")).toBe(9);
    expect(tookText(small)).toBe("8 meses");
    expect(tookText({ created_at: "2026-10-01T00:00:00Z", achieved_at: "2026-10-20T00:00:00Z" })).toBe("menos de 1 mês");
    expect(tookText({ created_at: "2026-10-01T00:00:00Z", achieved_at: null })).toBeNull();
  });

  it("as linhas da conquista: data, tempo, recebido do dia e o próximo degrau com o que falta", () => {
    const rows = conquestRows({ ...small, received_at_achievement: 505 }, all, money).map((r) => `${r.label}: ${nb(r.value)}`);
    expect(rows).toEqual([
      "Conquistada em: 15/10/2026",
      "Levou: 8 meses desde a criação",
      "Recebido por mês, naquele dia: R$ 505,00",
      "Próximo degrau: R$ 1.000,00 por mês, faltam R$ 300,00 por mês",
    ]);
    const floor = conquestRows({ ...small, income_mode: "floor", received_at_achievement: 480 }, [small], money);
    expect(floor.map((r) => r.label)).toEqual(["Conquistada em", "Levou", "No menor mês recebido, naquele dia"]);
    const value = conquestRows(achievedObjective({ created_at: "2026-10-15T15:00:00Z" }), [achievedObjective()], money);
    expect(value.map((r) => r.id)).toEqual(["date", "took"]);
    expect(conquestRows(achievedObjective({ achieved_at: null }), [], money)).toEqual([]);
  });
});
