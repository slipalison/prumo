import { describe, expect, it } from "vitest";
import type { Dimension, DimensionId } from "../../api/analysisTypes";
import { analysisAnswer, attentionWhere, scoresReading, warningsOf } from "./analysisStory";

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
    expect(attentionWhere(dims)).toBe("3 em Proventos e 3 em Rentabilidade");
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

describe("analysisAnswer", () => {
  it("responde a pergunta do título com a conta e o onde", () => {
    const dims = [dimension("diversification", 9, 6), dimension("dividends", 5, 3), dimension("returns", 6, 2), dimension("quality", 6, 2)];
    expect(analysisAnswer(dims, 13, 26)).toBe("13 das 26 regras medidas passaram do seu limite: 6 em Diversificação.");
  });

  it("um ponto só, no singular, e todos numa dimensão", () => {
    expect(analysisAnswer([dimension("returns", 6, 1), dimension("quality", 27, 0)], 1, 33)).toBe(
      "1 das 33 regras medidas passou do seu limite, em Rentabilidade.",
    );
    expect(analysisAnswer([dimension("quality", 6, 4)], 4, 6)).toBe("4 das 6 regras medidas passaram do seu limite, todos em Qualidade dos ativos.");
  });

  it("sem a contagem por dimensão (o servidor contou), só o total", () => {
    expect(analysisAnswer([dimension("returns", 6, 0)], 2, 6)).toBe("2 das 6 regras medidas passaram do seu limite.");
  });

  it("dentro dos limites e sem o que medir, sem inventar", () => {
    expect(analysisAnswer([dimension("returns", 6, 0)], 0, 6)).toBe("Está: as 6 regras medidas estão dentro dos seus limites.");
    expect(analysisAnswer([dimension("returns", 1, 0)], 0, 1)).toBe("Está: a regra medida está dentro do seu limite.");
    expect(analysisAnswer([dimension("returns", 0, 0)], 0, 0)).toBe("Ainda não há o que medir: as regras precisam de ativos, metas e proventos.");
  });
});

describe("scoresReading", () => {
  it("a dimensão com a menor pontuação, com a conta", () => {
    const dims = [dimension("diversification", 9, 6), dimension("dividends", 5, 3), dimension("returns", 6, 2)];
    expect(scoresReading(dims)).toBe("Diversificação tem a menor pontuação: 3 de 9 regras medidas dentro do limite.");
  });

  it("empatadas, as duas; uma regra só, no singular", () => {
    expect(scoresReading([dimension("returns", 2, 1), dimension("quality", 4, 2)])).toBe(
      "Rentabilidade e Qualidade dos ativos têm a menor pontuação: 1 de 2 regras medidas e 2 de 4 regras medidas dentro do limite.",
    );
    expect(scoresReading([dimension("quality", 1, 1)])).toBe("Qualidade dos ativos tem a menor pontuação: 0 de 1 regra medida dentro do limite.");
  });

  it("todas dentro do limite (com uma dimensão sem dado fora da conta)", () => {
    expect(scoresReading([dimension("returns", 2, 0), dimension("quality", 3, 0), dimension("dividends", 0, 0)])).toBe(
      "As 2 dimensões medidas têm todas as regras dentro do limite.",
    );
    expect(scoresReading([dimension("returns", 2, 0)])).toBe("Rentabilidade tem todas as regras medidas dentro do limite.");
  });

  it("sem regra medida, nada", () => {
    expect(scoresReading([dimension("returns", 0, 0)])).toBeUndefined();
    expect(scoresReading([])).toBeUndefined();
  });
});
