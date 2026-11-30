import { describe, expect, it } from "vitest";
import { placeLabels, type Box, type Mark } from "./labels";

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
    expect(sides.get("ITSA4")?.side).toBe("right");
    expect(sides.get("BTC")?.side).toBe("left");
    // Colado na marca, sem fio.
    expect(sides.get("ITSA4")?.leader).toBeUndefined();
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
    expect(sides.get("Sua carteira")?.side).toBe("right");
    expect(sides.has("HGLG11")).toBe(true);
    expect(sides.size).toBeLessThan(marks.length);
  });

  it("em cima e embaixo quando os lados estão tomados", () => {
    const wall = [mark("A", 20, 100), mark("B", 380, 100)];
    const sides = placeLabels([...wall, mark("LONGO-DEMAIS-PARA-O-LADO", 200, 100, { weight: 9 })], 400, 200);
    expect(sides.get("LONGO-DEMAIS-PARA-O-LADO")?.side).toBe("top");
    const bottom = placeLabels([mark("X", 120, 4, { weight: 1, label: "LONGO-DEMAIS-PARA-QUALQUER-LADO" })], 240, 200);
    expect(bottom.get("X")?.side).toBe("bottom");
  });

  it("quem não é destaque só ocupa o lugar: nem leva nome, nem deixa outro nome passar por cima", () => {
    const marks = [
      mark("ITSA4", 50, 50, { weight: 9, named: true }),
      mark("KNRI11", 100, 50, { weight: 1, named: false }),
    ];
    const sides = placeLabels(marks, 400, 200);
    expect(sides.has("KNRI11")).toBe(false);
    // À direita do ITSA4 está o KNRI11: o nome vai para outro lado.
    expect(sides.get("ITSA4")?.side).not.toBe("right");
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
    expect(sides.get("BTC")?.side).not.toBe("right");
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
    expect(sides.get("Sua carteira")?.side).toBe("right");
  });
});

const overlaps = (a: Box, b: Box) => a.x0 < b.x1 && b.x0 < a.x1 && a.y0 < b.y1 && b.y0 < a.y1;

/** Uma nuvem apertada: 24 bolhas numa área de 120 × 120, como os ativos parecidos no risco × retorno. */
function cloud(): Mark[] {
  return Array.from({ length: 24 }, (_, i) =>
    mark(`ATIV${String(i).padStart(2, "0")}`, 140 + (i % 6) * 20, 100 + Math.floor(i / 6) * 22, { weight: 24 - i, r: 8 }),
  );
}

describe("todos os nomes, com fio", () => {
  it("o ativo cercado de bolhas ganha o nome longe, com um fio da borda da bolha até o nome", () => {
    const marks = [
      mark("MEIO11", 200, 100, { weight: 1, r: 8 }),
      mark("A", 216, 100, { weight: 5, r: 8, named: false }),
      mark("B", 184, 100, { weight: 5, r: 8, named: false }),
      mark("C", 200, 84, { weight: 5, r: 8, named: false }),
      mark("D", 200, 116, { weight: 5, r: 8, named: false }),
    ];
    expect(placeLabels(marks, 400, 220).has("MEIO11")).toBe(false);
    const spot = placeLabels(marks, 400, 220, { leaders: true }).get("MEIO11");
    const leader = spot?.leader;
    if (!spot || !leader) throw new Error("o MEIO11 devia ter um fio");
    // O fio sai da borda da bolha (raio 8 a partir do centro)...
    expect(Math.hypot(leader.x1 - 200, leader.y1 - 100)).toBeCloseTo(8, 5);
    // ...e termina junto do nome (no começo, no fim ou no meio da caixa dele).
    const ends = [spot.box.x0 - 4, spot.box.x1 + 4, (spot.box.x0 + spot.box.x1) / 2];
    expect(Math.min(...ends.map((x) => Math.abs(x - leader.x2)))).toBeLessThan(0.01);
  });

  it("com fio, a nuvem apertada dá nome a mais ativos do que sem", () => {
    const without = placeLabels(cloud(), 480, 320);
    const withLeaders = placeLabels(cloud(), 480, 320, { leaders: true });
    expect(withLeaders.size).toBeGreaterThan(without.size);
    expect(withLeaders.size).toBeGreaterThanOrEqual(20);
  });

  it("nenhum nome cobre outro nome, e nenhum sai do desenho", () => {
    const spots = [...placeLabels(cloud(), 480, 320, { leaders: true }).values()];
    for (const [i, a] of spots.entries()) {
      expect(a.box.x0).toBeGreaterThanOrEqual(0);
      expect(a.box.x1).toBeLessThanOrEqual(480);
      for (const b of spots.slice(i + 1)) expect(overlaps(a.box, b.box)).toBe(false);
    }
  });

  it("quem é `named: false` continua sem nome, mesmo com fio", () => {
    const marks = [mark("ITSA4", 50, 50, { named: false }), mark("BTC", 200, 50)];
    const spots = placeLabels(marks, 400, 200, { leaders: true });
    expect(spots.has("ITSA4")).toBe(false);
    expect(spots.has("BTC")).toBe(true);
  });

  it("o fio de um ativo não corta o nome da carteira", () => {
    const marks = [
      mark("Sua carteira", 200, 100, { kind: "portfolio" }),
      ...Array.from({ length: 8 }, (_, i) => mark(`A${i}`, 196 + (i % 4) * 4, 92 + Math.floor(i / 4) * 16, { weight: 1, r: 7 })),
    ];
    const spots = placeLabels(marks, 400, 220, { leaders: true });
    const own = spots.get("Sua carteira");
    expect(own).toBeDefined();
    for (const [key, spot] of spots) {
      if (key === "Sua carteira" || !spot.leader || !own) continue;
      const { x1, y1, x2, y2 } = spot.leader;
      // Amostra o fio: nenhum ponto dele dentro da caixa do nome da carteira.
      for (let t = 0; t <= 1; t += 0.05) {
        const x = x1 + (x2 - x1) * t;
        const y = y1 + (y2 - y1) * t;
        const inside = x > own.box.x0 && x < own.box.x1 && y > own.box.y0 && y < own.box.y1;
        expect(inside).toBe(false);
      }
    }
  });
});
