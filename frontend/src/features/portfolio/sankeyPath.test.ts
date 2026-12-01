import { describe, expect, it } from "vitest";
import type { CompositionNode } from "../../lib/composition";
import { pathOf } from "./sankeyPath";

function node(id: string, parent: string | null, column: number): CompositionNode {
  return { id, label: id, value: 1, percent: 1, column, parent, assetClass: null, kind: parent ? "group" : "root", assets: 1 };
}

const NODES = [
  node("root", null, 0),
  node("rf", "root", 1),
  node("acoes", "root", 1),
  node("fin", "acoes", 2),
  node("itsa", "fin", 3),
  node("bbas", "fin", 3),
  node("tesouro", "rf", 2),
];

describe("pathOf", () => {
  it("um bloco do meio: de onde vem até a carteira e tudo o que sai dele", () => {
    expect([...pathOf(NODES, "fin")].sort()).toEqual(["acoes", "bbas", "fin", "itsa", "root"]);
  });

  it("uma folha: só a linha até a carteira", () => {
    expect([...pathOf(NODES, "itsa")].sort()).toEqual(["acoes", "fin", "itsa", "root"]);
  });

  it("a carteira: o diagrama inteiro", () => {
    expect(pathOf(NODES, "root").size).toBe(NODES.length);
  });

  it("um id que não existe não destaca nada", () => {
    expect(pathOf(NODES, "nada").size).toBe(0);
  });
});
