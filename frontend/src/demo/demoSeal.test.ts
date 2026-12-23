import { afterEach, describe, expect, it } from "vitest";
import { sealApi } from "../api/seal";
import { fakeSeal } from "../test/sealFake";
import { server } from "../test/server";
import { demoSealHandlers, sealScenarioOf, syncSealScenario } from "./demoSeal";

const LEVELS = ["FORT3", "KNRI11", "ALFA4", "TIJO11", "HOLD4", "PAPL11"].map((symbol) => () => fakeSeal(symbol).level);

afterEach(() => {
  syncSealScenario("#/ajustes/selo?selo=primeiro-uso");
  window.location.hash = "";
});

describe("o Selo Prumo na demonstração", () => {
  it("o endereço pede o estado; sem pedido ou com um que não existe, o de agora fica", () => {
    expect(sealScenarioOf("#/ajustes/selo?selo=com-notas")).toBe("com-notas");
    expect(sealScenarioOf("#/ajustes/selo?secao=notas&selo=erro")).toBe("erro");
    expect(sealScenarioOf("#/ajustes/selo?selo=outro")).toBeNull();
    expect(sealScenarioOf("#/ajustes/selo")).toBeNull();
    expect(syncSealScenario("#/ajustes/selo?selo=com-notas")).toBe(true);
    expect(syncSealScenario("#/ajustes/selo?selo=com-notas")).toBe(false);
    expect(syncSealScenario("#/carteira")).toBe(false);
  });

  it("com notas, há um papel em cada um dos seis níveis", () => {
    syncSealScenario("#/ajustes/selo?selo=com-notas");
    expect(LEVELS.map((level) => level())).toEqual(["all_met", "caveat", "attention", "not_met", "incomplete", "none"]);
  });

  it("sem nada no endereço, as ações já vêm com a calculada e os FIIs esperam a nota da pessoa", () => {
    const segment = (symbol: string) => fakeSeal(symbol).criteria.at(-1);
    syncSealScenario("#/ajustes/selo?selo=primeiro-uso");
    const graded = Object.fromEntries(["FORT3", "ALFA4", "GAMA11", "BETA3", "DELT3", "HOLD4", "NOVA3", "CURT3", "AERF3"].map((s) => [s, segment(s)]));
    expect(Object.fromEntries(Object.entries(graded).map(([s, c]) => [s, [c?.calculated?.segment_grade, c?.calculated?.history, c?.grade]]))).toEqual({
      FORT3: ["intermediate", "clean", "perennial"],
      ALFA4: ["perennial", "mixed", "perennial"],
      GAMA11: ["perennial", "worse", "intermediate"],
      BETA3: ["unstable", "worse", "unstable"],
      DELT3: ["perennial", "clean", "perennial"],
      HOLD4: ["unstable", "clean", "intermediate"],
      NOVA3: ["unstable", "short", "unstable"],
      CURT3: ["unstable", "short", "unstable"],
      AERF3: ["intermediate", "short", "intermediate"],
    });
    expect(Object.values(graded).every((c) => c?.source === "calculated" && c.grade_scope === null)).toBe(true);
    for (const symbol of ["SOLO3", "FAKE11", "TRXF11"]) expect(segment(symbol)).toMatchObject({ reason: "segment_not_graded", calculated: null });
  });

  it("a nota da pessoa vale no lugar da calculada, e as duas chegam à tela", () => {
    syncSealScenario("#/mercado/ativo/FORT3?secao=selo&selo=nota-minha-diferente");
    expect(fakeSeal("FORT3").criteria.at(-1)).toMatchObject({ source: "person", grade: "unstable", grade_scope: "asset", calculated: { grade: "perennial" } });
    syncSealScenario("#/mercado/ativo/DELT3?secao=selo&selo=nota-do-setor");
    expect(fakeSeal("DELT3").criteria.at(-1)).toMatchObject({ grade: "perennial", grade_scope: "segment" });
    expect(fakeSeal("HOLD4").criteria.at(-1)).toMatchObject({ grade: "intermediate", grade_scope: "sector" });
    syncSealScenario("#/ajustes/selo?selo=estabilidade-nao-lida");
    expect(fakeSeal("FORT3").criteria.at(-1)).toMatchObject({ state: "missing", reason: "stability_not_read", calculated: null });
    expect(fakeSeal("SOLO3").criteria.at(-1)).toMatchObject({ reason: "segment_not_graded" });
  });

  it("em cálculo, sem dado e no meio do caminho", () => {
    syncSealScenario("#/ajustes/selo?selo=calculo");
    expect(fakeSeal("FORT3")).toMatchObject({ level: "none", reason: "pending", criteria: [] });
    syncSealScenario("#/ajustes/selo?selo=sem-dado");
    expect(fakeSeal("FORT3").criteria.every((c) => c.state === "missing" && c.reason !== null)).toBe(true);
    expect(fakeSeal("KNRI11")).toMatchObject({ level: "incomplete" });
    syncSealScenario("#/ajustes/selo?selo=no-meio");
    expect(fakeSeal("DELT3").criteria.at(-1)).toMatchObject({ state: "met", grade_scope: "sector" });
    expect(fakeSeal("FORT3").criteria.at(-1)).toMatchObject({ state: "met", source: "calculated" });
  });

  it("um caso do tag along por endereço, e só ele muda", () => {
    const states = () => fakeSeal("HOLD4").criteria.map(({ criterion, state, reason }) => [criterion, state, reason]);
    syncSealScenario("#/mercado/ativo/HOLD4?secao=selo&selo=tag-along-4");
    const tagAlong = fakeSeal("HOLD4").criteria[2];
    expect(tagAlong).toMatchObject({ criterion: "tag_along", state: "met", value: 100 });
    expect(tagAlong?.facts.find((fact) => fact.label === "declared")?.value).toBe("300");
    const others = states().filter(([criterion]) => criterion !== "tag_along");
    syncSealScenario("#/mercado/ativo/HOLD4?secao=selo&selo=tag-along-13");
    expect(states()[2]).toEqual(["tag_along", "missing", "tag_along_not_read"]);
    expect(states().filter(([criterion]) => criterion !== "tag_along")).toEqual(others);
    for (let n = 1; n <= 13; n += 1) expect(sealScenarioOf(`#/x?selo=tag-along-${n}`)).toBe(`tag-along-${n}`);
    expect(sealScenarioOf("#/x?selo=tag-along-14")).toBeNull();
  });

  it("as rotas trocam o estado antes de responder", async () => {
    server.use(...demoSealHandlers);
    window.location.hash = "#/ajustes/selo?selo=erro";
    await expect(sealApi.settings()).rejects.toThrow();
    await expect(sealApi.one("FORT3")).rejects.toThrow();
    window.location.hash = "#/ajustes/selo?selo=com-notas";
    await expect(sealApi.many(["FORT3"])).resolves.toMatchObject({ seals: { FORT3: { level: "all_met" } } });
    window.location.hash = "#/ajustes/selo?selo=erro-ao-gravar";
    await expect(sealApi.change({ limits: { debt_met_max: 1 } })).rejects.toThrow();
  });
});
