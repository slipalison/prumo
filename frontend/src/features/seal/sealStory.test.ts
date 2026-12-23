import { beforeEach, describe, expect, it } from "vitest";
import type { SealCriterion, SealLevelCode } from "../../api/sealTypes";
import { createMoney } from "../../lib/money";
import { fakeBrief, fakeSeal, gradeEverything, setSealGrade, setSealScenario } from "../../test/sealFake";
import { bare, criterionOf } from "../../test/sealSamples";
import {
  bandModel,
  bandSummary,
  compareCell,
  compareLimit,
  debtYears,
  figureOf,
  incompleteShort,
  needsGrade,
  profitSummary,
  reasonLine,
  savedAnnouncement,
  sealHeadline,
  segmentPath,
  statesOf,
  yearFacts,
} from "./sealStory";

const money = createMoney(false);
/** A estabilidade que só a pessoa pode dar. */
const ungraded = bare("segment", "missing", { reason: "segment_not_graded" });
const headline = (level: SealLevelCode, criteria: SealCriterion[], reason: string | null = null) => sealHeadline({ level, reason, criteria });

describe("a frase do nível", () => {
  it("diz quantos critérios em cada estado e quais não estão em dia", () => {
    expect(headline("all_met", [bare("profit", "met"), bare("debt", "met"), bare("tag_along", "met"), bare("segment", "met")])).toBe("Os 4 critérios atendem.");
    expect(headline("caveat", [bare("profit", "met"), bare("debt", "caution"), bare("tag_along", "met"), bare("segment", "met")])).toBe(
      "3 critérios atendem e 1 fica em atenção: dívida líquida/EBITDA.",
    );
    expect(headline("attention", [bare("profit", "met"), bare("debt", "met"), bare("tag_along", "caution"), bare("segment", "caution")])).toBe(
      "2 critérios atendem e 2 ficam em atenção: tag along e estabilidade.",
    );
    expect(headline("attention", [bare("profit", "unmet"), bare("debt", "met"), bare("tag_along", "met"), bare("segment", "met")])).toBe(
      "3 critérios atendem e 1 não atende: lucro.",
    );
  });

  it("com nomes no meio, o ponto e vírgula separa os grupos", () => {
    expect(headline("not_met", [bare("vacancy", "unmet"), bare("properties", "unmet"), bare("leverage", "caution"), bare("segment", "met")])).toBe(
      "1 critério atende e 1 fica em atenção: alavancagem; 2 não atendem: vacância e imóveis.".replace(" e 1 fica", "; 1 fica"),
    );
    expect(headline("not_met", [bare("profit", "unmet"), bare("debt", "unmet"), bare("tag_along", "caution"), bare("segment", "caution")])).toBe(
      "2 critérios ficam em atenção: tag along e estabilidade; 2 não atendem: lucro e dívida líquida/EBITDA.",
    );
  });

  it("incompleto: o que falta vem primeiro, com a nota da pessoa na frente do dado", () => {
    expect(headline("incomplete", [bare("profit", "met"), bare("debt", "met"), bare("tag_along", "met"), ungraded])).toBe(
      "Falta a sua nota de estabilidade. Até aqui, 3 critérios atendem.",
    );
    expect(headline("incomplete", [bare("profit", "missing"), bare("debt", "missing"), bare("tag_along", "met"), bare("segment", "met")])).toBe(
      "Faltam os dados de lucro e dívida líquida/EBITDA. Até aqui, 2 critérios atendem.",
    );
    expect(headline("incomplete", [bare("profit", "missing"), bare("debt", "missing"), bare("tag_along", "missing"), ungraded])).toBe(
      "Faltam a sua nota de estabilidade e os dados de lucro, dívida líquida/EBITDA e tag along.",
    );
  });

  it("a estabilidade que o Prumo ainda não leu é falta de dado, não da pessoa", () => {
    const waiting = bare("segment", "missing", { reason: "stability_not_read" });
    expect(headline("incomplete", [bare("profit", "met"), bare("debt", "met"), bare("tag_along", "met"), waiting])).toBe("Falta o dado de estabilidade. Até aqui, 3 critérios atendem.");
  });

  it("não atende mesmo com falta: a falta não muda o nível, e a frase diz", () => {
    expect(headline("not_met", [bare("profit", "unmet"), bare("debt", "unmet"), bare("tag_along", "met"), ungraded])).toBe(
      "1 critério atende e 2 não atendem: lucro e dívida líquida/EBITDA. Falta a sua nota de estabilidade, que não muda o nível.",
    );
    expect(headline("not_met", [bare("profit", "unmet"), bare("debt", "unmet"), bare("tag_along", "missing"), ungraded])).toContain(
      "Faltam a sua nota de estabilidade e o dado de tag along, que não mudam o nível.",
    );
  });

  it("o que não se aplica sai da conta, e a frase diz", () => {
    expect(headline("all_met", [bare("profit", "met"), bare("debt", "not_applicable"), bare("tag_along", "met"), bare("segment", "met")])).toBe(
      "Os 3 critérios atendem. Dívida líquida/EBITDA não se aplica e fica fora da conta.",
    );
    expect(headline("caveat", [bare("profit", "not_applicable"), bare("debt", "not_applicable"), bare("tag_along", "met"), bare("segment", "caution")])).toContain(
      "Lucro e dívida líquida/EBITDA não se aplicam e ficam fora da conta.",
    );
  });

  it("sem selo, a frase é o motivo", () => {
    expect(sealHeadline(fakeSeal("PAPL11"))).toMatch(/^O selo vale para FII de tijolo e híbrido/);
  });
});

describe("o que falta, em poucas palavras", () => {
  it("a estabilidade, dado ou os dois; nada fora do incompleto", () => {
    expect(incompleteShort(fakeSeal("FAKE11"))).toBe("falta a estabilidade");
    expect(incompleteShort(fakeBrief("TRXF11"))).toBe("falta a estabilidade e dado");
    setSealGrade("asset", "TRXF11", "perennial");
    expect(incompleteShort(fakeSeal("TRXF11"))).toBe("falta dado");
    expect(incompleteShort(fakeSeal("FORT3"))).toBe("");
    expect(incompleteShort(fakeSeal("BETA3"))).toBe("");
    expect(incompleteShort({ level: "incomplete", reason: null, counts: { met: 0, caution: 0, unmet: 0, missing: 0, not_applicable: 0 }, states: {} })).toBe("");
  });

  it("quem precisa da nota da pessoa", () => {
    expect(needsGrade(undefined)).toBe(false);
    expect(needsGrade(fakeSeal("PAPL11"))).toBe(false);
    expect(needsGrade(fakeSeal("FORT3"))).toBe(false);
    expect(needsGrade(fakeSeal("SOLO3"))).toBe(true);
    expect(needsGrade(fakeSeal("FAKE11"))).toBe(true);
    setSealGrade("fund_segment", "Logística", "unstable");
    expect(needsGrade(fakeSeal("FAKE11"))).toBe(false);
    setSealScenario("stability-not-read");
    expect(needsGrade(fakeSeal("FORT3"))).toBe(false);
    expect(statesOf(fakeSeal("FORT3"))).toEqual(fakeBrief("FORT3").states);
  });
});

describe("cada critério", () => {
  beforeEach(gradeEverything);

  it("o número grande e o que ele mede", () => {
    expect(figureOf(criterionOf("FORT3", "profit"))).toEqual({ main: "10 de 10 anos com lucro", detail: "28 anos em bolsa" });
    expect(figureOf(criterionOf("ALFA4", "debt"))).toEqual({ main: "2,40×", detail: "o maior dos 5 exercícios (2024)" });
    expect(figureOf(criterionOf("FORT3", "debt", { value: -0.1, facts: [] }))).toEqual({ main: "−0,10×", detail: "caixa líquido, o maior dos exercícios" });
    expect(figureOf(criterionOf("BETA3", "debt"))).toEqual({ main: "EBITDA zero ou negativo", detail: "o exercício que decide (2024)" });
    expect(figureOf(criterionOf("FORT3", "tag_along"))).toEqual({ main: "100%", detail: "Novo Mercado · ação ON" });
    expect(figureOf(criterionOf("KNRI11", "vacancy"))).toEqual({ main: "4,2%", detail: "da área sem inquilino" });
    expect(figureOf(criterionOf("KNRI11", "properties"))).toEqual({ main: "21 imóveis", detail: "" });
    expect(figureOf(criterionOf("KNRI11", "properties", { value: 1 }))).toEqual({ main: "1 imóvel", detail: "" });
    expect(figureOf(criterionOf("KNRI11", "leverage"))).toEqual({ main: "3,0%", detail: "do patrimônio líquido" });
    expect(figureOf(criterionOf("FORT3", "segment"))).toEqual({ main: "Estável", detail: "" });
  });

  it("sem número, o motivo ocupa o lugar dele", () => {
    const debt = criterionOf("DELT3", "debt");
    expect(figureOf(debt)).toBeNull();
    expect(reasonLine(debt, money)).toMatch(/^Banco e seguradora/);
    expect(figureOf(bare("profit", "met"))).toBeNull();
    expect(figureOf(bare("debt", "met"))).toBeNull();
    expect(figureOf(bare("vacancy", "met"))).toBeNull();
    expect(reasonLine(criterionOf("FORT3", "debt"), money)).toBe("");
    expect(reasonLine(criterionOf("FORT3", "segment"), money)).toBe("");
  });

  it("onde o ativo está: o caminho sem repetir nome, ou que não há classificação", () => {
    expect(segmentPath(criterionOf("DELT3", "segment"))).toEqual(["Financeiro", "Intermediários Financeiros", "Bancos"]);
    expect(segmentPath(criterionOf("HOLD4", "segment"))).toEqual(["Financeiro", "Holdings Diversificadas"]);
    expect(segmentPath(criterionOf("TRXF11", "segment"))).toEqual(["Sem segmento declarado"]);
    expect(segmentPath(ungraded)).toEqual(["Sem classificação na B3"]);
  });

  it("os exercícios da dívida: o que decide vai marcado, o que falta diz que falta", () => {
    expect(debtYears(criterionOf("ALFA4", "debt")).filter((y) => y.key)).toEqual([{ year: 2024, text: "2,40×", key: true }]);
    expect(debtYears(criterionOf("BETA3", "debt")).find((y) => y.year === 2024)?.text).toBe("EBITDA zero ou negativo");
    expect(debtYears(bare("debt", "missing", { facts: [{ label: "2023", value: null, unit: "multiple", key: false }] }))[0]?.text).toBe("sem número");
  });

  it("o resumo das barras do lucro diz os anos sem lucro e os sem número", () => {
    expect(profitSummary(criterionOf("FORT3", "profit"))).toBe("Lucro em 10 de 10 exercícios.");
    expect(profitSummary(criterionOf("BETA3", "profit"))).toMatch(/^Lucro em 4 de 10 exercícios; sem lucro em 2019, 2020, 2021, 2023, 2024 e 2025\.$/);
    const facts = [
      { label: "2024", value: null, unit: "brl", key: false },
      { label: "2025", value: "10", unit: "brl", key: false },
      { label: "governance", value: "basic", unit: "", key: false },
    ];
    expect(yearFacts(bare("profit", "met", { facts }))).toHaveLength(2);
    expect(profitSummary(bare("profit", "met", { facts }))).toBe("Lucro em 1 de 2 exercícios; sem número em 2024.");
  });
});

describe("a régua de faixas", () => {
  it("menor é o que atende: três faixas, os dois limites e a marca do valor", () => {
    const model = bandModel(criterionOf("ALFA4", "debt"));
    expect(model?.bands.map((b) => b.state)).toEqual(["met", "caution", "unmet"]);
    expect(model?.ticks.map((t) => t.text)).toEqual(["2×", "3×"]);
    expect(model?.marker.at).toBeCloseTo(40);
    expect(model?.marker.beyond).toBe(false);
  });

  it("maior é o que atende (imóveis): as faixas se invertem", () => {
    expect(bandModel(criterionOf("KNRI11", "properties"))?.bands.map((b) => b.state)).toEqual(["unmet", "caution", "met"]);
  });

  it("valor além da ponta encosta nela com a seta; caixa líquido fica no zero", () => {
    expect(bandModel(criterionOf("ALFA4", "debt", { value: 40 }))?.marker).toEqual({ at: 100, beyond: true });
    expect(bandModel(criterionOf("FORT3", "debt", { value: -2 }))?.marker).toEqual({ at: 0, beyond: false });
  });

  it("limites iguais são um só; zero nos dois não divide por zero; sem número não há régua", () => {
    const same = bandModel(criterionOf("ALFA4", "debt", { limits: { met: 2, caution: 2 } }));
    expect(same?.ticks).toHaveLength(1);
    expect(same?.bands.map((b) => b.state)).toEqual(["met", "unmet"]);
    expect(bandModel(criterionOf("FORT3", "debt", { limits: { met: 0, caution: 0 }, value: 0.4 }))?.marker).toEqual({ at: 40, beyond: false });
    expect(bandModel(bare("debt", "missing"))).toBeNull();
  });

  it("em texto: o valor, a faixa e de onde a onde ela vai", () => {
    expect(bandSummary(criterionOf("ALFA4", "debt"))).toBe("2,40×: na faixa de atenção, de 2× a 3×.");
    expect(bandSummary(criterionOf("FORT3", "debt"))).toMatch(/na faixa que atende, até 2×\.$/);
    expect(bandSummary(criterionOf("ALFA4", "debt", { value: 5, state: "unmet" }))).toBe("5,00×: na faixa que não atende, acima de 3×.");
    expect(bandSummary(criterionOf("KNRI11", "properties"))).toMatch(/a partir de \d+\.$/);
    expect(bandSummary(criterionOf("KNRI11", "properties", { value: 1, state: "unmet" }))).toMatch(/abaixo de \d+\.$/);
    expect(bandSummary(criterionOf("KNRI11", "properties", { state: "caution" }))).toMatch(/de atenção, de \d+ a \d+\.$/);
    expect(bandSummary(bare("debt", "missing"))).toBe("");
  });
});

describe("a célula de Comparar", () => {
  it("o estado com o número, o motivo curto ou a nota", () => {
    setSealGrade("asset", "FORT3", "perennial");
    expect(compareCell(fakeSeal("FORT3"), "profit")).toEqual({ state: "met", label: "Atende", detail: "10 de 10" });
    expect(compareCell(fakeSeal("ALFA4"), "debt")).toEqual({ state: "caution", label: "Atenção", detail: "2,40×" });
    expect(compareCell(fakeSeal("DELT3"), "debt")).toEqual({ state: "not_applicable", label: "Não se aplica", detail: "banco ou seguradora" });
    expect(compareCell(fakeSeal("FORT3"), "segment")).toEqual({ state: "met", label: "Atende", detail: "Estável, sua" });
    // A calculada continua dita quando a da pessoa é outra.
    setSealGrade("asset", "FORT3", "unstable");
    expect(compareCell(fakeSeal("FORT3"), "segment")?.detail).toBe("Instável, sua (calculada: Estável)");
    expect(compareCell(fakeSeal("ALFA4"), "segment")).toEqual({ state: "met", label: "Atende", detail: "Estável, calculada" });
    expect(compareCell(fakeSeal("FAKE11"), "segment")).toEqual({ state: "missing", label: "Falta a sua nota", detail: "" });
    setSealScenario("stability-not-read");
    expect(compareCell(fakeSeal("ALFA4"), "segment")).toEqual({ state: "missing", label: "Sem dado", detail: "ainda não lido" });
    setSealScenario("normal");
    expect(compareCell(fakeSeal("KNRI11"), "debt")).toBeNull();
    expect(compareCell({ ...fakeSeal("FORT3"), criteria: [bare("debt", "missing", { reason: "codigo_novo" })] }, "debt")?.detail).toBe("");
  });

  it("o limite no nome da linha", () => {
    expect(compareLimit([fakeSeal("FORT3")], "debt")).toBe("atende até 2×; atenção até 3×");
    expect(compareLimit([fakeSeal("FAKE11")], "properties")).toBe("atende a partir de 10; atenção a partir de 5");
    expect(compareLimit([], "debt")).toBe("");
  });
});

describe("o que se ouve depois de gravar", () => {
  it("o nível novo, e o desfeito", () => {
    expect(savedAnnouncement("BETA3", fakeSeal("BETA3"))).toBe("Gravado. O selo de BETA3 agora: Não atende.");
    expect(savedAnnouncement("BETA3", fakeSeal("BETA3"), { undone: true })).toBe("Desfeito. O selo de BETA3 agora: Não atende.");
    expect(savedAnnouncement("BETA3", undefined)).toBe("Gravado.");
    expect(savedAnnouncement("BETA3", fakeSeal("FORT3"), { undone: true })).toBe("Desfeito.");
  });

  it("quem tira a nota ouve para onde ela voltou", () => {
    const cleared = { cleared: true };
    expect(savedAnnouncement("FORT3", fakeSeal("FORT3"), cleared)).toBe("Gravado. FORT3 voltou à nota calculada, Estável. O selo agora: Atende a tudo.");
    setSealGrade("sector", "Bens Industriais", "unstable");
    expect(savedAnnouncement("FORT3", fakeSeal("FORT3"), cleared)).toMatch(/^Gravado\. FORT3 voltou à nota do setor, Instável\. O selo agora: /);
    expect(savedAnnouncement("FAKE11", fakeSeal("FAKE11"), cleared)).toBe("Gravado. O selo de FAKE11 agora: Incompleto.");
  });
});
