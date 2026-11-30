import { describe, expect, it } from "vitest";
import { composition, goalGap, pointsMagnitude, trackPosition } from "./goalsStory";

describe("goalsStory", () => {
  it("a distância é hoje menos a meta, em pontos", () => {
    expect(goalGap(69.8, 35)).toBeCloseTo(34.8);
    expect(goalGap(23, 30)).toBeCloseTo(-7);
  });

  it("dentro da folga do selo (0,5 p.p.) é zero: na meta", () => {
    expect(goalGap(30.5, 30)).toBe(0);
    expect(goalGap(29.5, 30)).toBe(0);
    expect(goalGap(0, 0)).toBe(0);
    expect(goalGap(30.6, 30)).toBeCloseTo(0.6);
  });

  it("sem número não inventa distância", () => {
    expect(goalGap(Number.NaN, 30)).toBe(0);
    expect(goalGap(30, Number.POSITIVE_INFINITY)).toBe(0);
  });

  it("escreve o módulo em p.p., sem sinal (o sentido vai na palavra)", () => {
    expect(pointsMagnitude(34.8)).toBe("34,8 p.p.");
    expect(pointsMagnitude(-7)).toBe("7,0 p.p.");
  });

  it("o traço fica dentro do trilho", () => {
    expect(trackPosition(69.8)).toBe(69.8);
    expect(trackPosition(-2)).toBe(0);
    expect(trackPosition(130)).toBe(100);
    expect(trackPosition(Number.NaN)).toBe(0);
  });
});

describe("composition", () => {
  const none = { br_stocks: 0, br_reits: 0, intl_stocks: 0, us_reits: 0, crypto: 0, fixed_income: 0, intl_fixed_income: 0 };

  it("as classes com meta, da maior para a menor, e a maior no título", () => {
    const parts = composition({ ...none, fixed_income: 35, br_stocks: 30, crypto: 5 });
    expect(parts.rows.map((row) => row.key)).toEqual(["fixed_income", "br_stocks", "crypto"]);
    expect(parts.title).toBe("Renda Fixa tem a maior meta: 35%");
    expect(parts.single).toBe(false);
  });

  it("empate na maior meta cita as duas", () => {
    expect(composition({ ...none, fixed_income: 40, br_stocks: 40, crypto: 20 }).title).toBe(
      "Ações Nacionais e Renda Fixa têm a maior meta: 40% cada",
    );
  });

  it("uma classe só é frase, sem rosca; nenhuma meta, nada", () => {
    expect(composition({ ...none, fixed_income: 100 })).toEqual({
      rows: [{ key: "fixed_income", label: "Renda Fixa", value: 100 }],
      title: "Todas as metas em Renda Fixa.",
      single: true,
    });
    expect(composition(none)).toEqual({ rows: [], title: null, single: true });
  });
});
