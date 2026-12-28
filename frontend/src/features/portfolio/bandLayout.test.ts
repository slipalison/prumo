import { describe, expect, it } from "vitest";
import type { AssetClass } from "../../api/types";
import { bandLabel, bandOrder, goalBands, type GoalBand } from "./bandLayout";
import type { ClassShare } from "./portfolioStory";

const shares = (rows: Partial<Record<AssetClass, readonly [number, number]>>): ClassShare[] =>
  Object.entries(rows).map(([assetClass, [current, target]]) => ({ assetClass: assetClass as AssetClass, current, target }));

/** A carteira inventada do exemplo da especificação. */
const FAR = shares({
  fixed_income: [47, 25],
  br_stocks: [23, 20],
  br_reits: [13, 20],
  intl_stocks: [7, 24],
  us_reits: [4, 6],
  crypto: [6, 5],
});

const OPTIONS = { width: 1000, gap: 4, ribbonHeight: 30 };
const bandsOf = (classes: ClassShare[], options: Partial<Parameters<typeof goalBands>[1]> = {}) => goalBands(classes, { ...OPTIONS, ...options });
const order = (bands: ReadonlyArray<{ assetClass: AssetClass }>) => bands.map((band) => band.assetClass);
const band = (bands: GoalBand[], assetClass: AssetClass): GoalBand => {
  const found = bands.find((one) => one.assetClass === assetClass);
  if (!found) throw new Error(`sem ${assetClass}`);
  return found;
};
const endOf = ({ start, size }: { start: number; size: number }) => start + size;

describe("a ordem das faixas", () => {
  it("vai da mais acima para a mais abaixo da meta: as duas do título ficam nas pontas", () => {
    expect(order(bandOrder(FAR))).toEqual(["fixed_income", "br_stocks", "crypto", "us_reits", "br_reits", "intl_stocks"]);
    expect(bandsOf(FAR).filter((one) => one.lead).map((one) => one.assetClass)).toEqual(["fixed_income", "intl_stocks"]);
  });

  it("no empate, a maior primeiro; classe sem meta e sem valor fica de fora", () => {
    expect(order(bandOrder(shares({ crypto: [5, 5], fixed_income: [95, 95], us_reits: [0, 0] })))).toEqual(["fixed_income", "crypto"]);
  });

  it("sem meta nenhuma, da maior para a menor fatia, só quem tem valor", () => {
    const plain = shares({ crypto: [3, 0], fixed_income: [60, 0], br_stocks: [37, 0], br_reits: [0, 0] });
    expect(order(bandOrder(plain))).toEqual(["fixed_income", "br_stocks", "crypto"]);
    expect(bandsOf(plain).every((one) => one.goal.size === 0)).toBe(true);
  });

  it("a ordem pedida vale enquanto as classes são as mesmas", () => {
    const held: AssetClass[] = ["crypto", "fixed_income", "br_stocks", "br_reits", "intl_stocks", "us_reits"];
    expect(order(bandsOf(FAR, { order: held }))).toEqual(held);
    expect(order(bandsOf(FAR, { order: ["crypto", "fixed_income"] }))).toEqual(order(bandOrder(FAR)));
    expect(order(bandsOf(FAR, { order: [...held.slice(1), "intl_fixed_income"] }))).toEqual(order(bandOrder(FAR)));
  });
});

describe("a largura de cada classe", () => {
  it("é a parte dela, com o vão entre as vizinhas e sem vão nas pontas", () => {
    const bands = bandsOf(FAR);
    // 4 px de vão em 1.000 px: 0,2% de cada lado que tem vizinho.
    expect(band(bands, "fixed_income").today).toEqual({ start: 0, size: 46.8 });
    expect(band(bands, "br_stocks").today.start).toBeCloseTo(47.2, 6);
    expect(band(bands, "br_stocks").today.size).toBeCloseTo(22.6, 6);
    expect(endOf(band(bands, "intl_stocks").today)).toBeCloseTo(100, 6);
    expect(endOf(band(bands, "intl_stocks").goal)).toBeCloseTo(100, 6);
  });

  it("a classe pequena não some: tem ao menos 2 px", () => {
    const bands = bandsOf(shares({ fixed_income: [99.7, 90], crypto: [0.3, 10] }));
    expect((band(bands, "crypto").today.size / 100) * OPTIONS.width).toBeCloseTo(2, 6);
  });

  it("metas que não somam 100% deixam o fim da faixa vazio; o que passa de 100% cabe nela", () => {
    expect(endOf(band(bandsOf(shares({ fixed_income: [60, 40], crypto: [40, 20] })), "crypto").goal)).toBeCloseTo(59.8, 6);
    const over = bandsOf(shares({ fixed_income: [60.1, 60], crypto: [40, 60] }));
    expect(endOf(over.at(-1)?.today ?? { start: 0, size: 0 })).toBeCloseTo(100, 6);
    expect(endOf(over.at(-1)?.goal ?? { start: 0, size: 0 })).toBeCloseTo(100, 6);
  });

  it("largura zero (antes da medida) não quebra a conta", () => {
    expect(bandsOf(FAR, { width: 0 }).every((one) => Number.isFinite(one.today.size) && !one.ribbon.includes("NaN"))).toBe(true);
  });
});

describe("a fita", () => {
  /** Os quatro cantos: em cima à esquerda e à direita, embaixo à direita e à esquerda. */
  function corners(ribbon: string): number[] {
    const numbers = (ribbon.match(/-?\d+(?:\.\d+)?/g) ?? []).map(Number);
    return [0, 2, 8, 10].map((at) => numbers[at] ?? Number.NaN);
  }

  it("liga o trecho de hoje ao da meta, e afina em quem está acima", () => {
    const { today, goal, ribbon } = band(bandsOf(FAR), "fixed_income");
    expect(corners(ribbon)).toEqual([today.start, endOf(today), endOf(goal), goal.start].map((one) => Number(one.toFixed(3))));
    expect(ribbon.endsWith("Z")).toBe(true);
    expect(goal.size).toBeLessThan(today.size);
  });

  it("nunca se cruzam: cada uma termina antes de a seguinte começar, em cima e embaixo", () => {
    const bands = bandsOf(FAR);
    for (const [index, next] of bands.slice(1).entries()) {
      const before = bands[index] as GoalBand;
      expect(endOf(before.today)).toBeLessThanOrEqual(next.today.start);
      expect(endOf(before.goal)).toBeLessThanOrEqual(next.goal.start);
    }
  });

  it("meta zero com dinheiro: a fita fecha em ponta, e não há trecho na faixa da meta", () => {
    const { goal, ribbon } = band(bandsOf(shares({ fixed_income: [97, 100], crypto: [3, 0] })), "crypto");
    expect(goal.size).toBe(0);
    const [, , bottomRight, bottomLeft] = corners(ribbon);
    expect(bottomRight).toBe(bottomLeft);
  });

  it("meta e nada dentro: a fita nasce de um ponto", () => {
    const { today, ribbon } = band(bandsOf(shares({ fixed_income: [100, 95], us_reits: [0, 5] })), "us_reits");
    expect(today.size).toBe(0);
    const [topLeft, topRight] = corners(ribbon);
    expect(topLeft).toBe(topRight);
  });

  it("tudo na meta: nenhuma classe em destaque, e as fitas descem quase retas", () => {
    const bands = bandsOf(shares({ fixed_income: [50.2, 50], br_stocks: [29.9, 30], crypto: [19.9, 20] }));
    expect(bands.some((one) => one.lead)).toBe(false);
    for (const { today, goal } of bands) expect(Math.abs(today.start - goal.start)).toBeLessThan(0.5);
  });

  it("sete classes: todas na faixa, da esquerda para a direita", () => {
    const seven = [...FAR.map((one) => (one.assetClass === "fixed_income" ? { ...one, current: 41 } : one)), ...shares({ intl_fixed_income: [6, 5] })];
    const starts = bandsOf(seven).map((one) => one.today.start);
    expect(starts).toHaveLength(7);
    expect([...starts].sort((a, b) => a - b)).toEqual(starts);
  });
});

describe("o texto dentro da faixa", () => {
  it("encurta até caber: nome e número, nome curto, só o número, nada", () => {
    expect(bandLabel("br_stocks", 24, 240)).toEqual({ name: "Ações Nacionais", percent: "24,0%" });
    expect(bandLabel("br_stocks", 24, 125)).toEqual({ name: "Ações BR", percent: "24,0%" });
    expect(bandLabel("br_stocks", 24, 60)).toEqual({ name: null, percent: "24,0%" });
    expect(bandLabel("br_stocks", 24, 30)).toEqual({ name: null, percent: null });
  });

  it("na faixa da meta vai só o número: o nome já está em cima", () => {
    expect(bandLabel("br_stocks", 20, 400, true)).toEqual({ name: null, percent: "20,0%" });
    expect(bandLabel("br_stocks", 20, 20, true)).toEqual({ name: null, percent: null });
  });
});
