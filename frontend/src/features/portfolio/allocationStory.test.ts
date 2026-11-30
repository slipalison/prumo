import { describe, expect, it } from "vitest";
import type { AllocationAsset, AllocationPoint } from "../../api/allocationHistoryTypes";
import type { Asset } from "../../api/types";
import {
  againstStart,
  classAt,
  classesWithoutTarget,
  classesWithTarget,
  classSeries,
  concentrationOf,
  concentrationSeries,
  concentrationTimeTitle,
  concentrationTitle,
  distanceSeries,
  distanceTitle,
  hasHistory,
  holdingsAt,
  holdingsOf,
  monthGrid,
  plainNumber,
  positionsTitle,
  readPositions,
  summedDistance,
  sumTitle,
  targetsNote,
} from "./allocationStory";

/** Um fim de mês FICTÍCIO: renda fixa, ações e FIIs, com a meta de cada um. */
function point(date: string, fixed: number, stocks: number, reits: number, targets = { fixed: 35, stocks: 30, reits: 10 }): AllocationPoint {
  return {
    date,
    classes: [
      { asset_class: "br_stocks", percent: stocks, target_percent: targets.stocks },
      { asset_class: "br_reits", percent: reits, target_percent: targets.reits },
      { asset_class: "fixed_income", percent: fixed, target_percent: targets.fixed },
    ],
    assets: [
      { asset_id: "a-fixed", percent: fixed },
      { asset_id: "a-stocks", percent: stocks },
      { asset_id: "a-reits", percent: reits },
    ].sort((a, b) => b.percent - a.percent),
  };
}

const CATALOG: AllocationAsset[] = [
  { asset_id: "a-fixed", symbol: null, name: "Tesouro IPCA+ 2035", asset_class: "fixed_income" },
  { asset_id: "a-stocks", symbol: "ITSA4", name: "Itaúsa", asset_class: "br_stocks" },
  { asset_id: "a-reits", symbol: "KNRI11", name: "Kinea", asset_class: "br_reits" },
];

const SERIES = [point("2025-11-28", 78.2, 13.8, 8), point("2026-05-29", 74, 18, 8), point("2026-11-25", 69.8, 23.2, 7)];

describe("monthGrid", () => {
  it("vai do primeiro ao último mês e deixa o mês sem foto em branco", () => {
    const grid = monthGrid([point("2026-01-30", 70, 20, 10), point("2026-03-31", 68, 22, 10), point("2026-04-29", 67, 23, 10)]);
    expect(grid.dates).toEqual(["2026-01-30", "2026-02-28", "2026-03-31", "2026-04-29"]);
    expect(grid.cells.map((c) => c?.date ?? null)).toEqual(["2026-01-30", null, "2026-03-31", "2026-04-29"]);
  });

  it("atravessa a virada do ano e conta fevereiro bissexto", () => {
    const grid = monthGrid([point("2023-12-29", 70, 20, 10), point("2024-03-28", 70, 20, 10)]);
    expect(grid.dates).toEqual(["2023-12-29", "2024-01-31", "2024-02-29", "2024-03-28"]);
  });

  it("sem pontos, não há grade", () => {
    expect(monthGrid([])).toEqual({ dates: [], cells: [] });
  });
});

describe("distância da meta", () => {
  it("a classe que não veio no ponto tinha fatia e meta zeradas", () => {
    expect(classAt(SERIES[0] as AllocationPoint, "crypto")).toEqual({ percent: 0, target: 0 });
    expect(classAt(SERIES[0] as AllocationPoint, "br_stocks")).toEqual({ percent: 13.8, target: 30 });
  });

  it("a série de uma classe leva a fatia e a meta mês a mês, com null na lacuna", () => {
    const grid = monthGrid([point("2026-01-30", 70, 20, 10), point("2026-03-31", 68, 22, 10)]);
    expect(classSeries(grid, "br_stocks")).toEqual({ percent: [20, null, 22], target: [30, null, 30] });
  });

  it("separa as classes com meta, da mais longe para a mais perto, das sem meta", () => {
    const last: AllocationPoint = {
      date: "2026-11-25",
      classes: [
        { asset_class: "br_stocks", percent: 23, target_percent: 30 },
        { asset_class: "crypto", percent: 3.1, target_percent: 0 },
        { asset_class: "fixed_income", percent: 69.8, target_percent: 35 },
        { asset_class: "intl_stocks", percent: 0, target_percent: 20 },
      ],
      assets: [],
    };
    expect(classesWithTarget(last).map((c) => [c.assetClass, Math.round(c.gap * 10) / 10])).toEqual([
      ["fixed_income", 34.8],
      ["intl_stocks", -20],
      ["br_stocks", -7],
    ]);
    expect(classesWithoutTarget(last)).toEqual([{ assetClass: "crypto", percent: 3.1 }]);
  });

  it("a soma é Σ |fatia − meta| ÷ 2", () => {
    // |69,8 − 35| + |23,2 − 30| + |7 − 10| = 34,8 + 6,8 + 3 = 44,6; metade: 22,3.
    expect(summedDistance(SERIES[2] as AllocationPoint)).toBeCloseTo(22.3, 6);
    const grid = monthGrid([SERIES[0] as AllocationPoint, SERIES[2] as AllocationPoint]);
    const sums = distanceSeries(grid);
    expect(sums).toHaveLength(13);
    expect(sums[1]).toBeNull();
    expect(sums[0]).toBeCloseTo(summedDistance(SERIES[0] as AllocationPoint), 6);
  });

  it("hasHistory pede dois fins de mês", () => {
    expect(hasHistory([])).toBe(false);
    expect(hasHistory([SERIES[0] as AllocationPoint])).toBe(false);
    expect(hasHistory(SERIES)).toBe(true);
  });

  it("o título conta a classe mais longe da meta e o que ela fez", () => {
    expect(distanceTitle(SERIES)).toBe("Renda Fixa foi de 78,2% para 69,8% desde nov/2025; a meta é 35,0%");
  });

  it("a classe que não saiu do lugar 'segue em'", () => {
    expect(distanceTitle([point("2026-01-30", 69.8, 23.2, 7), point("2026-02-27", 69.82, 23.2, 7)])).toBe(
      "Renda Fixa segue em 69,8% desde jan/2026; a meta é 35,0%",
    );
  });

  it("todas as classes com meta na meta: diz isso", () => {
    expect(distanceTitle([point("2026-01-30", 35, 30, 10), point("2026-02-27", 35.2, 29.8, 10)])).toBe("Todas as classes com meta estão na meta");
  });

  it("sem dois meses ou sem meta, o título é só o nome do gráfico", () => {
    expect(distanceTitle([])).toBe("Distância da meta ao longo do tempo");
    expect(distanceTitle([SERIES[0] as AllocationPoint])).toBe("Distância da meta ao longo do tempo");
    const noTarget = (date: string) => point(date, 70, 20, 10, { fixed: 0, stocks: 0, reits: 0 });
    expect(distanceTitle([noTarget("2026-01-30"), noTarget("2026-02-27")])).toBe("Distância da meta ao longo do tempo");
  });

  it("o título da soma diz se caiu, subiu ou ficou", () => {
    expect(sumTitle(SERIES)).toBe("A distância somada até as metas caiu de 30,7 para 22,3 p.p. desde nov/2025");
    expect(sumTitle([point("2026-01-30", 40, 30, 10), point("2026-02-27", 60, 30, 10)])).toBe(
      "A distância somada até as metas subiu de 2,5 para 12,5 p.p. desde jan/2026",
    );
    expect(sumTitle([point("2026-01-30", 70, 20, 10), point("2026-02-27", 70.02, 20, 10)])).toBe(
      "A distância somada até as metas segue em 22,5 p.p. desde jan/2026",
    );
    expect(sumTitle([])).toBe("Distância somada até as metas");
  });

  it("a nota diz de que meta o desenho fala", () => {
    expect(targetsNote(null, "2025-11-28", "2026-11-25")).toBe("contra a meta de hoje");
    expect(targetsNote("2025-10-01", "2025-11-28", "2026-11-25")).toBe("contra a meta de cada mês");
    expect(targetsNote("2026-06-01", "2025-11-28", "2026-11-25")).toBe("contra a meta de cada mês desde 01/06/2026; antes, a de hoje");
    expect(targetsNote("2026-12-01", "2025-11-28", "2026-11-25")).toBe(
      "contra a meta de hoje; o histórico das metas começa em 01/12/2026",
    );
  });
});

describe("concentração", () => {
  it("o número efetivo é 1 ÷ Σ peso², em qualquer escala", () => {
    expect(concentrationOf([25, 25, 25, 25])).toEqual({ effective: 4, largest: 25, count: 4 });
    expect(concentrationOf([1, 1])).toEqual({ effective: 2, largest: 50, count: 2 });
    const skewed = concentrationOf([69.8, 23, 7.2]);
    expect(skewed?.effective).toBeCloseTo(1 / (0.698 ** 2 + 0.23 ** 2 + 0.072 ** 2), 6);
    expect(skewed?.largest).toBeCloseTo(69.8, 6);
  });

  it("peso zero, negativo ou ausente não é posição", () => {
    expect(concentrationOf([100, 0, -5, Number.NaN])).toEqual({ effective: 1, largest: 100, count: 1 });
    expect(concentrationOf([])).toBeNull();
    expect(concentrationOf([0, 0])).toBeNull();
  });

  it("a série leva null no mês sem foto", () => {
    const series = concentrationSeries(monthGrid([point("2026-01-30", 70, 20, 10), point("2026-03-31", 50, 30, 20)]));
    expect(series[1]).toBeNull();
    expect(series[0]?.largest).toBe(70);
    expect(series[2]?.largest).toBe(50);
  });

  it("os ativos de hoje vêm do maior para o menor, com o nome que a tela mostra", () => {
    const assets = [
      { id: "a", symbol: "ITSA4", display_name: "Itaúsa", current_value: 300, quantity: 1 },
      { id: "b", symbol: null, display_name: "Tesouro IPCA+ 2035", current_value: 700, quantity: 1 },
      { id: "c", symbol: "VAZIO3", display_name: "Sem valor", current_value: 0, quantity: 0 },
    ] as Asset[];
    const held = holdingsOf(assets);
    expect(held.map((h) => [h.id, h.name, Math.round(h.percent * 100) / 100])).toEqual([
      ["b", "Tesouro IPCA+ 2035", 70],
      ["a", "ITSA4", 30],
    ]);
    expect(holdingsOf([])).toEqual([]);
  });

  it("os ativos de um ponto usam o cadastro e deixam de fora quem não está nele", () => {
    const p: AllocationPoint = { date: "2026-11-25", classes: [], assets: [{ asset_id: "a-stocks", percent: 60 }, { asset_id: "gone", percent: 40 }] };
    expect(holdingsAt(p, CATALOG)).toEqual([{ id: "a-stocks", name: "ITSA4", percent: 60 }]);
  });

  it("o título de hoje conta o número efetivo e o maior ativo", () => {
    const holdings = holdingsAt(SERIES[2] as AllocationPoint, CATALOG);
    expect(concentrationTitle(holdings)).toBe("A carteira equivale a 1,8 ativos de mesmo peso; o maior, Tesouro IPCA+ 2035, é 69,8%");
    expect(concentrationTitle([{ id: "a", name: "ITSA4", percent: 100 }])).toBe("A carteira tem um ativo só: ITSA4");
    expect(concentrationTitle([])).toBeNull();
  });

  it("o título no tempo diz o que eram, e 'como em' quando não mudou", () => {
    const grid = monthGrid(SERIES);
    expect(concentrationTimeTitle(concentrationSeries(grid), grid.dates)).toBe(
      "A carteira equivale a 1,8 ativos de mesmo peso; eram 1,6 em nov/2025",
    );
    const flat = monthGrid([point("2026-01-30", 70, 20, 10), point("2026-02-27", 70, 20, 10)]);
    expect(concentrationTimeTitle(concentrationSeries(flat), flat.dates)).toBe("A carteira equivale a 1,9 ativos de mesmo peso, como em jan/2026");
    expect(concentrationTimeTitle([], [])).toBe("Concentração da carteira ao longo do tempo");
    expect(concentrationTimeTitle([{ effective: 2, largest: 50, count: 2 }], ["2026-01-30"])).toBe("Concentração da carteira ao longo do tempo");
  });

  it("compara com o começo em palavras, sem seta", () => {
    expect(againstStart(3.1, 2.4, plainNumber, "nov/2025", "o mesmo")).toBe("0,7 acima de nov/2025");
    expect(againstStart(2.4, 3.1, plainNumber, "nov/2025", "o mesmo")).toBe("0,7 abaixo de nov/2025");
    expect(againstStart(3.1, 3.12, plainNumber, "nov/2025", "o mesmo")).toBe("o mesmo de nov/2025");
  });

  it("o número simples tem uma casa", () => {
    expect(plainNumber(3.14159)).toBe("3,1");
    expect(plainNumber(1234.5)).toBe("1.234,5");
  });
});

/** Uma posição FICTÍCIA para as contas de lucro e prejuízo. */
function position(id: string, over: Partial<Asset>): Asset {
  return {
    id,
    symbol: id.toUpperCase(),
    display_name: id,
    asset_class: "br_stocks",
    quantity: 10,
    price_source: "quote",
    return_percent: null,
    unrealized_gain: null,
    ...over,
  } as Asset;
}

describe("posições no lucro e no prejuízo", () => {
  const assets = [
    position("a", { return_percent: 12, unrealized_gain: 120 }),
    position("b", { return_percent: 30, unrealized_gain: 60 }),
    position("c", { return_percent: -8.5, unrealized_gain: -85 }),
    position("d", { return_percent: 0, unrealized_gain: 0 }),
    position("e", { return_percent: null, unrealized_gain: null }),
    position("f", { price_source: "missing" }),
    // Ativo só cadastrado, sem compra: não é posição.
    position("g", { quantity: 0 }),
  ];

  it("separa lucro, prejuízo, sem variação e o que não dá para medir", () => {
    const { counts, measured } = readPositions(assets);
    expect(counts).toEqual({ profit: 2, loss: 1, flat: 1, noCost: 1, noPrice: 1 });
    expect(measured.map((m) => m.id)).toEqual(["b", "a", "d", "c"]);
    expect(measured[0]).toMatchObject({ name: "B", percent: 30, gain: 60 });
  });

  it("sem preço médio nunca é lucro nem prejuízo", () => {
    const { counts } = readPositions([position("x", {}), position("y", {})]);
    expect(counts).toEqual({ profit: 0, loss: 0, flat: 0, noCost: 2, noPrice: 0 });
  });

  it("o título conta quantas estão no lucro e diz o que ficou de fora", () => {
    expect(positionsTitle({ profit: 9, loss: 1, flat: 1, noCost: 1, noPrice: 0 })).toBe("9 de 11 posições estão no lucro; 1 sem preço médio");
    expect(positionsTitle({ profit: 1, loss: 2, flat: 0, noCost: 0, noPrice: 2 })).toBe("1 de 3 posições está no lucro; 2 sem cotação");
    expect(positionsTitle({ profit: 2, loss: 1, flat: 1, noCost: 1, noPrice: 1 })).toBe(
      "2 de 4 posições estão no lucro; 1 sem preço médio; 1 sem cotação",
    );
  });

  it("todas, nenhuma, e a única", () => {
    expect(positionsTitle({ profit: 5, loss: 0, flat: 0, noCost: 0, noPrice: 0 })).toBe("Todas as 5 posições medidas estão no lucro");
    expect(positionsTitle({ profit: 0, loss: 5, flat: 0, noCost: 0, noPrice: 0 })).toBe("Nenhuma das 5 posições medidas está no lucro");
    expect(positionsTitle({ profit: 1, loss: 0, flat: 0, noCost: 0, noPrice: 0 })).toBe("A única posição medida está no lucro");
    expect(positionsTitle({ profit: 0, loss: 1, flat: 0, noCost: 0, noPrice: 0 })).toBe("A única posição medida não está no lucro");
  });

  it("nada a medir: diz por quê, ou fica sem título quando não há posição", () => {
    expect(positionsTitle({ profit: 0, loss: 0, flat: 0, noCost: 3, noPrice: 1 })).toBe("Sem preço médio para medir o lucro das posições");
    expect(positionsTitle({ profit: 0, loss: 0, flat: 0, noCost: 0, noPrice: 2 })).toBe("Sem cotação para medir o lucro das posições");
    expect(positionsTitle({ profit: 0, loss: 0, flat: 0, noCost: 0, noPrice: 0 })).toBeNull();
  });
});
