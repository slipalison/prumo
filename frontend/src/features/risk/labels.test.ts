import { describe, expect, it } from "vitest";
import { placeLabels, type Mark } from "./labels";

const mark = (key: string, cx: number, cy: number, extra: Partial<Mark> = {}): Mark => ({
  key,
  label: key,
  kind: "asset",
  cx,
  cy,
  r: 6,
  ...extra,
});

describe("nomes das marcas do risco × retorno", () => {
  it("põe à direita quando cabe e vira para o outro lado na borda", () => {
    const sides = placeLabels([mark("ITSA4", 50, 50), mark("BTC", 395, 50)], 400, 200);
    expect(sides.get("ITSA4")).toBe("right");
    expect(sides.get("BTC")).toBe("left");
  });

  it("a carteira escolhe primeiro; quem não cabe fica sem nome à vista", () => {
    const marks = [
      mark("KNRI11", 100, 100, { weight: 1 }),
      mark("Sua carteira", 102, 100, { kind: "portfolio" }),
      mark("HGLG11", 100, 103, { weight: 2 }),
      mark("BTLG11", 101, 101, { weight: 0.5 }),
      mark("MXRF11", 99, 102, { weight: 0.4 }),
      mark("TRXF11", 100, 99, { weight: 0.3 }),
    ];
    const sides = placeLabels(marks, 400, 200);
    expect(sides.get("Sua carteira")).toBe("right");
    expect(sides.has("HGLG11")).toBe(true);
    expect(sides.size).toBeLessThan(marks.length);
  });

  it("em cima e embaixo quando os lados estão tomados", () => {
    const wall = [mark("A", 20, 100), mark("B", 380, 100)];
    const sides = placeLabels([...wall, mark("LONGO-DEMAIS-PARA-O-LADO", 200, 100, { weight: 9 })], 400, 200);
    expect(sides.get("LONGO-DEMAIS-PARA-O-LADO")).toBe("top");
    const bottom = placeLabels([mark("X", 120, 4, { weight: 1, label: "LONGO-DEMAIS-PARA-QUALQUER-LADO" })], 240, 200);
    expect(bottom.get("X")).toBe("bottom");
  });

  it("quem não é destaque só ocupa o lugar: nem leva nome, nem deixa outro nome passar por cima", () => {
    const marks = [
      mark("ITSA4", 50, 50, { weight: 9, named: true }),
      mark("KNRI11", 100, 50, { weight: 1, named: false }),
    ];
    const sides = placeLabels(marks, 400, 200);
    expect(sides.has("KNRI11")).toBe(false);
    // À direita do ITSA4 está o KNRI11: o nome vai para outro lado.
    expect(sides.get("ITSA4")).not.toBe("right");
  });

  it("o destaque leva o nome mesmo por cima de uma bolha, mas nunca por cima da carteira", () => {
    const marks = [
      mark("BTC", 100, 100, { weight: 1, named: true }),
      mark("A", 116, 100, { weight: 5, named: false, r: 9 }),
      mark("B", 84, 100, { weight: 5, named: false, r: 9 }),
      mark("C", 100, 84, { weight: 5, named: false, r: 9 }),
      mark("D", 100, 116, { weight: 5, named: false, r: 9 }),
      mark("Sua carteira", 128, 100, { kind: "portfolio" }),
    ];
    const sides = placeLabels(marks, 400, 200);
    expect(sides.has("BTC")).toBe(true);
    expect(sides.get("BTC")).not.toBe("right");
    expect(sides.has("A")).toBe(false);
  });

  it("a carteira leva o nome mesmo por cima de uma bolha", () => {
    const marks = [
      mark("Sua carteira", 30, 100, { kind: "portfolio" }),
      mark("MXRF11", 46, 100, { weight: 1, r: 9 }),
      mark("BTLG11", 30, 82, { weight: 0.5 }),
      mark("TRXF11", 30, 118, { weight: 0.4 }),
    ];
    const sides = placeLabels(marks, 300, 200);
    expect(sides.get("Sua carteira")).toBe("right");
  });
});
