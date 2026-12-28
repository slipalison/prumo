import { describe, expect, it } from "vitest";
import type { ClassShare } from "./portfolioStory";
import { innerSector, OUTER_TURN, outerDash, RING, ringRows } from "./ringLayout";

const CLASSES: ClassShare[] = [
  { assetClass: "crypto", current: 0, target: 10 },
  { assetClass: "br_stocks", current: 25, target: 50 },
  { assetClass: "fixed_income", current: 75, target: 40 },
  { assetClass: "us_reits", current: 0, target: 0 },
];

describe("a volta dos anéis", () => {
  it("segue o tamanho de hoje; cada classe começa onde a anterior termina, nos dois anéis", () => {
    const rows = ringRows(CLASSES);
    expect(rows.map((row) => row.assetClass)).toEqual(["fixed_income", "br_stocks", "crypto"]);
    expect(rows.map((row) => row.today)).toEqual([
      { start: 0, end: 0.75 },
      { start: 0.75, end: 1 },
      { start: 1, end: 1 },
    ]);
    expect(rows.map((row) => row.goal.start)).toEqual([0, 0.4, 0.9]);
    expect(rows.at(-1)?.goal.end).toBeCloseTo(1, 9);
  });

  it("carteira sem valor: ninguém ocupa o anel de fora, e o de dentro continua inteiro", () => {
    const rows = ringRows(CLASSES.map((one) => ({ ...one, current: 0 })));
    expect(rows.every((row) => row.today.start === row.today.end)).toBe(true);
    expect(rows.at(-1)?.goal.end).toBeCloseTo(1, 9);
  });
});

describe("o traço do anel de fora", () => {
  it("tira o vão da classe e começa depois de metade dele", () => {
    const { length, offset } = outerDash({ start: 0.25, end: 0.75 });
    expect(length).toBeCloseTo(OUTER_TURN / 2 - RING.gap, 6);
    expect(offset).toBeCloseTo(-(OUTER_TURN / 4 + RING.gap / 2), 6);
  });

  it("a classe pequena ainda se vê, e a que está sozinha fecha a volta", () => {
    expect(outerDash({ start: 0.999, end: 1 }).length).toBeGreaterThan(1);
    expect(outerDash({ start: 0, end: 1 })).toEqual({ length: OUTER_TURN, offset: 0 });
  });
});

describe("o contorno do anel de dentro", () => {
  it("é um trecho fechado, com o arco longo só em quem passa de meia volta", () => {
    expect(innerSector({ start: 0, end: 0.25 })).toMatch(/^M.+A50\.5 50\.5 0 0 1 .+L.+A42 42 0 0 0 .+Z$/);
    expect(innerSector({ start: 0, end: 0.75 })).toContain("A50.5 50.5 0 1 1");
  });

  it("sem largura para o vão, não desenha nada", () => {
    expect(innerSector({ start: 0.5, end: 0.5 })).toBe("");
  });
});
