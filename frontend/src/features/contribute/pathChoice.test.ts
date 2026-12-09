import { describe, expect, it } from "vitest";
import { sampleIncomeObjective, sampleObjective } from "../../test/objectivesHandlers";
import { aportarHref, choiceFromAddress, type PathChoice } from "./pathChoice";

/*
 * O endereço do Aportar com o caminho escolhido (revisão do designer, I3):
 * `#/aportar?objetivo=<id>&caminho=<balanced|directed|basket>&cesta=<classes>`.
 * FICTÍCIO.
 */

const saved = sampleIncomeObjective({ id: "g-1", strategy: { kind: "directed", classes: [{ asset_class: "br_reits", share: 100 }], objective_id: "g-1" } });
const plain = sampleObjective({ id: "o-1" });
const objectives = [saved, plain];
/** As classes com régua (as que servem à cesta), com a meta de cada uma. */
const measured = [
  { asset_class: "br_stocks" as const, percent: 20, target_percent: 30 },
  { asset_class: "br_reits" as const, percent: 10, target_percent: 10 },
];

const query = (href: string) => new URLSearchParams(href.split("?")[1] ?? "");
const read = (search: string) => choiceFromAddress(new URLSearchParams(search), objectives, measured);

describe("o endereço do Aportar", () => {
  it("leva o objetivo, o caminho e as classes, e volta igual", () => {
    const basket: PathChoice = { objectiveId: "g-1", params: { kind: "basket", classes: [{ asset_class: "br_stocks", share: 60 }, { asset_class: "br_reits", share: 40 }] } };
    expect(aportarHref(basket)).toBe("#/aportar?objetivo=g-1&caminho=basket&cesta=br_stocks%3A60%2Cbr_reits%3A40");
    expect(choiceFromAddress(query(aportarHref(basket)), objectives, measured)).toEqual(basket);
    const directed: PathChoice = { objectiveId: "o-1", params: { kind: "directed", classes: [{ asset_class: "fixed_income", share: 100 }] } };
    expect(choiceFromAddress(query(aportarHref(directed)), objectives, measured)).toEqual(directed);
    // Pela meta da carteira não tem classes; sem objetivo, o endereço não o inventa.
    expect(aportarHref({ objectiveId: null, params: { kind: "balanced" } })).toBe("#/aportar?caminho=balanced");
    expect(read("caminho=balanced")).toEqual({ objectiveId: null, params: { kind: "balanced" } });
  });

  it("sem nada no endereço, ou com um objetivo que não está em andamento, cai no padrão", () => {
    expect(read("")).toBeNull();
    expect(read("outra=1")).toBeNull();
    expect(read("objetivo=sumiu&caminho=basket&cesta=br_stocks:100")).toBeNull();
  });

  it("só o objetivo: traz o caminho guardado em Estratégias, como no seletor; sem guardado, pela meta da carteira", () => {
    expect(read("objetivo=g-1")).toEqual({ objectiveId: "g-1", params: { kind: "directed", classes: [{ asset_class: "br_reits", share: 100 }] } });
    expect(read("objetivo=o-1")).toEqual({ objectiveId: "o-1", params: { kind: "balanced" } });
    // Caminho desconhecido vale como ausente.
    expect(read("objetivo=o-1&caminho=outro")).toEqual({ objectiveId: "o-1", params: { kind: "balanced" } });
  });

  it("o caminho sem classes: as guardadas, se do mesmo tipo; senão, o padrão do seletor", () => {
    expect(read("objetivo=g-1&caminho=directed")).toEqual({ objectiveId: "g-1", params: { kind: "directed", classes: [{ asset_class: "br_reits", share: 100 }] } });
    expect(read("objetivo=o-1&caminho=directed")).toEqual({ objectiveId: "o-1", params: { kind: "directed", classes: [] } });
    // A cesta sem classes: as que têm régua, pela meta (30 e 10 → 75% e 25%).
    expect(read("objetivo=g-1&caminho=basket")).toEqual({
      objectiveId: "g-1",
      params: { kind: "basket", classes: [{ asset_class: "br_stocks", share: 75 }, { asset_class: "br_reits", share: 25 }] },
    });
  });

  it("a cesta fica só com as classes que têm régua; classe ou parte inválida sai", () => {
    expect(read("objetivo=g-1&caminho=basket&cesta=fixed_income:50,br_reits:50")).toEqual({
      objectiveId: "g-1",
      params: { kind: "basket", classes: [{ asset_class: "br_reits", share: 50 }] },
    });
    expect(read("caminho=directed&cesta=nada:10,br_reits:x,br_stocks:100")).toEqual({
      objectiveId: null,
      params: { kind: "directed", classes: [{ asset_class: "br_stocks", share: 100 }] },
    });
  });
});
