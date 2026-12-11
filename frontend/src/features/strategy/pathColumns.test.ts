import { describe, expect, it } from "vitest";
import { CANDIDATE_SEEDS, DEFAULT_SETTINGS, basketMembersOf } from "../../test/basketFake";
import { buildStrategies, exampleModel } from "../../test/strategyFake";
import { pathRowKey, pathsPremise } from "./pathColumns";

const reits = [{ asset_class: "br_reits" as const, share: 100 }];
const stocks = [{ asset_class: "br_stocks" as const, share: 100 }];

describe("pathsPremise: a premissa da conta dos caminhos", () => {
  it("muda com o prazo, a cesta e o sob medida: cada caminho vira uma linha nova e a ordem é recalculada", () => {
    const model = { ...exampleModel(), basket: (["br_stocks", "br_reits"] as const).map((c) => basketMembersOf(c, CANDIDATE_SEEDS[c], DEFAULT_SETTINGS, true)) };
    const base = pathsPremise(buildStrategies(model, { deadline: "2028-12", mix: null, basket: reits }));
    expect(pathsPremise(buildStrategies(model, { deadline: "2030-06", mix: null, basket: reits }))).not.toBe(base);
    expect(pathsPremise(buildStrategies(model, { deadline: "2028-12", mix: null, basket: stocks }))).not.toBe(base);
    const half = [
      { asset_class: "br_reits" as const, share: 50 },
      { asset_class: "br_stocks" as const, share: 50 },
    ];
    expect(pathsPremise(buildStrategies(model, { deadline: "2028-12", mix: half, basket: reits }))).not.toBe(base);
  });

  it("a mesma premissa calculada de novo, com outros números, é a mesma conta: as linhas não se movem", () => {
    const model = exampleModel();
    const first = buildStrategies(model, { deadline: "2028-12", mix: null, basket: null });
    const again = { ...first, strategies: first.strategies.map((entry) => ({ ...entry, required_contribution: (entry.required_contribution ?? 0) + 1 })) };
    expect(pathsPremise(again)).toBe(pathsPremise(first));
    const [entry] = first.strategies;
    if (!entry) throw new Error("sem caminhos");
    expect(pathRowKey(pathsPremise(again), entry)).toBe(pathRowKey(pathsPremise(first), entry));
  });
});
