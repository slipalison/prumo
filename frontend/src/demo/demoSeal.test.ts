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

  it("em cálculo, sem dado e no meio do caminho", () => {
    syncSealScenario("#/ajustes/selo?selo=calculo");
    expect(fakeSeal("FORT3")).toMatchObject({ level: "none", reason: "pending", criteria: [] });
    syncSealScenario("#/ajustes/selo?selo=sem-dado");
    expect(fakeSeal("FORT3").criteria.every((c) => c.state === "missing" && c.reason !== null)).toBe(true);
    expect(fakeSeal("KNRI11")).toMatchObject({ level: "incomplete" });
    syncSealScenario("#/ajustes/selo?selo=no-meio");
    expect(fakeSeal("DELT3").criteria.at(-1)).toMatchObject({ state: "met", grade_scope: "sector" });
    expect(fakeSeal("FORT3").criteria.at(-1)).toMatchObject({ state: "missing", reason: "segment_not_graded" });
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
