import { describe, expect, it } from "vitest";
import { SEAL_LIMIT_KEYS } from "../../api/sealTypes";
import { fakeSealSettings, patchSeal } from "../../test/sealFake";
import { defaultChange, limitBlocks, limitLabel, limitsSummary, pairChange, pairError, parseLimit, unmetRule } from "./sealLimits";

const blockOf = (kind: "company" | "fund", index: number) => {
  const block = limitBlocks(fakeSealSettings(), kind)[index];
  const pair = block?.pairs[0];
  if (!block || !pair) throw new Error("sem o bloco");
  return { block, pair };
};

describe("os blocos de limite", () => {
  it("três por tipo, na ordem dos critérios; o lucro tem dois pares", () => {
    expect(limitBlocks(fakeSealSettings(), "company").map((b) => [b.name, b.pairs.length])).toEqual([["Lucro", 2], ["Dívida líquida/EBITDA", 1], ["Tag along", 1]]);
    expect(limitBlocks(fakeSealSettings(), "fund").map((b) => b.name)).toEqual(["Vacância física", "Imóveis", "Alavancagem"]);
    const keys = [...limitBlocks(fakeSealSettings(), "company"), ...limitBlocks(fakeSealSettings(), "fund")].flatMap((b) => b.pairs.flatMap((p) => [p.met.key, p.caution.key]));
    expect(new Set(keys)).toEqual(new Set(SEAL_LIMIT_KEYS));
    // Limite que o servidor não mandou não vira bloco pela metade.
    expect(limitBlocks({ ...fakeSealSettings(), limits: [] }, "company")).toEqual([]);
  });

  it("cada campo tem nome próprio para o leitor de tela", () => {
    const labels = fakeSealSettings().limits.map(limitLabel);
    expect(new Set(labels).size).toBe(SEAL_LIMIT_KEYS.length);
    expect(labels).toContain("Dívida líquida/EBITDA, atende até, em vezes");
    expect(labels).toContain("Vacância física, atenção até, em por cento");
    expect(labels).toContain("Imóveis, atende a partir de");
  });
});

describe("o que a pessoa digita", () => {
  it("aceita vírgula e a unidade no fim; arredonda em quatro casas", () => {
    const { pair } = blockOf("company", 1);
    expect(parseLimit(pair.met, "2,5")).toEqual({ value: 2.5, error: null });
    expect(parseLimit(pair.met, "2,5×")).toEqual({ value: 2.5, error: null });
    expect(parseLimit(pair.met, "2,123456")).toEqual({ value: 2.1235, error: null });
    expect(parseLimit(blockOf("fund", 0).pair.met, "12%")).toEqual({ value: 12, error: null });
  });

  it("vazio, letra e fora da faixa dizem o que cabe", () => {
    const { pair } = blockOf("company", 1);
    expect(parseLimit(pair.met, "").error).toBe("Digite um número, ou volte ao padrão.");
    expect(parseLimit(pair.met, "abc").error).toBe("Digite um número, ou volte ao padrão.");
    expect(parseLimit(pair.met, "9999").error).toMatch(/^Use de \d+ a \d+\.$/);
    expect(parseLimit(blockOf("company", 0).pair.met, "7,5").error).toMatch(/^Use um número inteiro de \d+ a \d+\.$/);
  });
});

describe("o par", () => {
  it("invertido não grava e diz qual falta ajustar, e até onde", () => {
    const { pair } = blockOf("company", 1);
    expect(pairError(pair, 4, 3, "met")).toBe("Falta ajustar a Atenção: ela precisa ser 4× ou mais. Só grava quando os dois combinam.");
    expect(pairError(pair, 2, 1, "caution")).toBe("Falta ajustar o Atende: ele precisa ser 1× ou menos. Só grava quando os dois combinam.");
    expect(pairError(pair, 4, 5, "met")).toBe("");
    const tag = blockOf("company", 2).pair;
    expect(pairError(tag, 70, 80, "met")).toBe("Falta ajustar a Atenção: ela precisa ser 70% ou menos. Só grava quando os dois combinam.");
    expect(pairError(tag, 80, 90, "caution")).toBe("Falta ajustar o Atende: ele precisa ser 90% ou mais. Só grava quando os dois combinam.");
  });

  it("manda só o que mudou, os dois juntos quando os dois mudaram, e sabe voltar", () => {
    const { block, pair } = blockOf("company", 1);
    expect(pairChange(block, pair, 2, 3)).toBeNull();
    expect(pairChange(block, pair, 1.5, 3)).toEqual({ patch: { limits: { debt_met_max: 1.5 } }, undo: { limits: { debt_met_max: null } }, before: "2× e 3×" });
    expect(pairChange(block, pair, 4, 5)?.patch).toEqual({ limits: { debt_met_max: 4, debt_caution_max: 5 } });
    patchSeal({ limits: { debt_met_max: 1, debt_caution_max: 2 } });
    const changed = blockOf("company", 1);
    // Com o limite já mudado, o Desfazer volta ao da pessoa, não ao padrão.
    expect(pairChange(changed.block, changed.pair, 1.5, 2)?.undo).toEqual({ limits: { debt_met_max: 1 } });
  });

  it("voltar ao padrão: um critério ou todos; nada quando nada mudou", () => {
    const all = () => limitBlocks(fakeSealSettings(), "company");
    expect(defaultChange(all())).toBeNull();
    patchSeal({ limits: { debt_met_max: 1 } });
    expect(defaultChange([blockOf("company", 1).block])).toEqual({ patch: { limits: { debt_met_max: null } }, undo: { limits: { debt_met_max: 1 } }, before: "1× e 3×" });
    expect(defaultChange(all())?.before).toBe("1 limite seu");
    patchSeal({ limits: { tag_along_met_min: 90 } });
    expect(defaultChange(all())?.before).toBe("2 limites seus");
  });

  it("os limites de antes e a terceira linha, por extenso", () => {
    expect(limitsSummary(blockOf("company", 0).block)).toMatch(/^\d+ e \d+; \d+ e \d+$/);
    expect(limitsSummary(blockOf("fund", 0).block, (l) => l.default)).toMatch(/^\d+% e \d+%$/);
    expect(unmetRule(blockOf("company", 1).pair, 3)).toBe("acima de 3×");
    expect(unmetRule(blockOf("fund", 1).pair, 5)).toBe("menos de 5");
  });
});
