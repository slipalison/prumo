import { describe, expect, it } from "vitest";
import { clusterOrder } from "./correlationOrder";

/** Uma matriz de correlação a partir dos grupos: `inside` no mesmo grupo, `across` entre grupos. */
function blocks(groups: number[], inside: number, across: number): number[][] {
  return groups.map((g, i) => groups.map((h, j) => (i === j ? 1 : g === h ? inside : across)));
}

describe("ordem da matriz por grupo", () => {
  it("com menos de três ativos, fica a ordem de entrada", () => {
    expect(clusterOrder([])).toEqual([]);
    expect(clusterOrder([[1]])).toEqual([0]);
    expect(clusterOrder([[1, 0.2], [0.2, 1]])).toEqual([0, 1]);
  });

  it("junta os ativos do mesmo grupo, mesmo embaralhados na entrada", () => {
    // Três grupos intercalados: 0 3 6 | 1 4 7 | 2 5.
    const groups = [0, 1, 2, 0, 1, 2, 0, 1];
    const order = clusterOrder(blocks(groups, 0.8, 0.1));
    expect([...order].sort((a, b) => a - b)).toEqual([0, 1, 2, 3, 4, 5, 6, 7]);
    const seen = order.map((i) => groups[i]);
    // Cada grupo vira um trecho contínuo: o número de trocas de grupo é o de grupos menos um.
    const changes = seen.filter((g, k) => k > 0 && g !== seen[k - 1]).length;
    expect(changes).toBe(2);
    // O primeiro da leitura é o primeiro da entrada (o maior peso).
    expect(order[0]).toBe(0);
  });

  it("par sem número conta como sem relação", () => {
    const values: Array<Array<number | null>> = [
      [1, null, 0.9, null],
      [null, 1, null, 0.9],
      [0.9, null, 1, null],
      [null, 0.9, null, 1],
    ];
    const order = clusterOrder(values);
    const pos = (i: number) => order.indexOf(i);
    expect(Math.abs(pos(0) - pos(2))).toBe(1);
    expect(Math.abs(pos(1) - pos(3))).toBe(1);
  });

  it("vira um trecho para as pontas que se encostam serem as mais parecidas", () => {
    // Dois pares (0,1) e (2,3); o 1 anda com o 2 mais que o 0 com o 2: o 1 fica no meio.
    const values = [
      [1, 0.9, 0.1, 0.0],
      [0.9, 1, 0.5, 0.2],
      [0.1, 0.5, 1, 0.9],
      [0.0, 0.2, 0.9, 1],
    ];
    expect(clusterOrder(values)).toEqual([0, 1, 2, 3]);
  });

  it("dá sempre a mesma ordem para a mesma matriz", () => {
    const values = blocks([0, 0, 1, 1, 2, 2, 0], 0.7, 0.2);
    expect(clusterOrder(values)).toEqual(clusterOrder(values));
  });
});
