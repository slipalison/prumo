import { describe, expect, it } from "vitest";
import type { Dimension, DimensionId } from "../../api/analysisTypes";
import { attentionWhere, verdictHint, warningsOf } from "./analysisStory";

/** Uma dimensão fictícia com `warnings` pontos a ver entre `measured` regras medidas. */
function dimension(id: DimensionId, measured: number, warnings: number): Dimension {
  const ok = measured - warnings;
  return { id, rules: [], score: { ok, measured, no_data: 0, percent: measured > 0 ? (ok / measured) * 100 : null } };
}

describe("warningsOf", () => {
  it("são as regras medidas que não estão ok", () => {
    expect(warningsOf(dimension("dividends", 5, 3))).toBe(3);
    expect(warningsOf(dimension("dividends", 0, 0))).toBe(0);
  });
});

describe("attentionWhere", () => {
  it("a dimensão com mais pontos", () => {
    const dims = [dimension("diversification", 9, 6), dimension("dividends", 5, 3), dimension("returns", 6, 2), dimension("quality", 6, 2)];
    expect(attentionWhere(dims)).toBe("6 em Diversificação");
  });

  it("empatadas, todas", () => {
    const dims = [dimension("diversification", 9, 1), dimension("dividends", 5, 3), dimension("returns", 6, 3)];
    expect(attentionWhere(dims)).toBe("3 em Dividendos e 3 em Rentabilidade");
  });

  it("todos numa dimensão só, e um ponto só", () => {
    expect(attentionWhere([dimension("quality", 6, 4), dimension("returns", 4, 0)])).toBe("todos em Qualidade dos ativos");
    expect(attentionWhere([dimension("quality", 6, 0), dimension("returns", 4, 1)])).toBe("em Rentabilidade");
  });

  it("sem ponto a ver, nada", () => {
    expect(attentionWhere([dimension("quality", 6, 0)])).toBeNull();
    expect(attentionWhere([])).toBeNull();
  });
});

describe("verdictHint", () => {
  it("onde estão os pontos e de quantas regras medidas saíram", () => {
    const dims = [dimension("diversification", 9, 6), dimension("dividends", 5, 3), dimension("returns", 6, 2), dimension("quality", 6, 2)];
    expect(verdictHint(dims, 13, 26)).toBe("6 em Diversificação; 13 das 26 regras com o que medir passaram do seu limite.");
  });

  it("um ponto só, no singular", () => {
    expect(verdictHint([dimension("returns", 6, 1), dimension("quality", 27, 0)], 1, 33)).toBe(
      "Em Rentabilidade: 1 das 33 regras com o que medir passou do seu limite.",
    );
  });

  it("sem a contagem por dimensão (o servidor contou), só o total", () => {
    expect(verdictHint([dimension("returns", 6, 0)], 2, 6)).toBe("2 das 6 regras com o que medir passaram do seu limite.");
  });
});
