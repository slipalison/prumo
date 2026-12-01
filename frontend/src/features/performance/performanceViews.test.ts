import { describe, expect, it } from "vitest";
import type { AssetAttribution, NetWorth, PerformanceYear, YearIndex } from "../../api/performanceTypes";
import { createMoney } from "../../lib/money";
import { sampleNetWorth, samplePerformance } from "../../test/performanceHandlers";
import { assetBars, BARS_PER_SIDE, partialNote } from "./attributionRows";
import { bridgeMonths } from "./bridgeMonths";
import {
  attributionReading,
  attributionTitle,
  bridgeLabel,
  bridgeTitle,
  returnRange,
  rollingRange,
  rollingReading,
  rollingTitle,
  TITLE_NEGATIVE_PP,
} from "./performanceStory";
import { rollingWindows, type RollingWindow } from "./rollingCdi";

/** O Intl escreve o espaço inseparável entre "R$" e o número (e antes de "mil"). */
const plain = (text: string) => text.replaceAll(" ", " ");

const YEAR = { from: "2025-11-25", to: "2026-11-25" };

function index(months: Array<number | null>): YearIndex {
  return { months, accumulated: months, return_percent: null, accumulated_percent: null, as_of: null };
}

/** Um ano fictício: a carteira e o CDI de cada mês (`null` onde não há série). */
function year(y: number, months: Array<number | null>, cdi: Array<number | null>): PerformanceYear {
  return {
    year: y,
    months,
    return_percent: 0,
    cdi_percent: null,
    accumulated: months,
    accumulated_percent: 0,
    benchmarks: { cdi: index(cdi) },
  };
}

const n = null;
const twelve = (value: number) => Array.from({ length: 12 }, () => value);

describe("rollingWindows", () => {
  // Série de 15/11/2024 a 30/11/2026: nov/2024 começa no meio (não abre janela).
  const years = [
    year(2024, [n, n, n, n, n, n, n, n, n, n, 5, 1], [n, n, n, n, n, n, n, n, n, n, 0.5, 1]),
    year(2025, twelve(1), twelve(1)),
    year(2026, [...twelve(2).slice(0, 11), n], [...twelve(1).slice(0, 11), n]),
  ];

  it("uma janela por fim de mês com 12 meses fechados antes; a diferença é composta", () => {
    const perf = samplePerformance({ years, window: { from: "2024-11-15", to: "2026-11-30" } });
    const windows = rollingWindows(perf);
    // Dez/2024 a nov/2025 é a primeira; a de nov/2026 entra porque a série chegou ao fim do mês.
    expect(windows).toHaveLength(13);
    expect(windows[0]).toMatchObject({ first: "2024-12", end: "2025-11-30" });
    expect(windows[0]?.portfolio).toBeCloseTo((1.01 ** 12 - 1) * 100, 10);
    expect(windows[0]?.excess).toBeCloseTo(0, 10);
    const last = windows.at(-1) as RollingWindow;
    expect(last).toMatchObject({ first: "2025-12", end: "2026-11-30" });
    // Dez/2025 a 1% e onze meses de 2026 a 2%, contra o CDI a 1% nos doze.
    const portfolio = 1.01 * 1.02 ** 11 - 1;
    expect(last.portfolio).toBeCloseTo(portfolio * 100, 10);
    expect(last.excess).toBeCloseTo(((1 + portfolio) / 1.01 ** 12 - 1) * 100, 10);
  });

  it("o mês corrente só fecha janela no último dia; mês sem CDI publicado não vira zero", () => {
    const today = samplePerformance({ years, window: { from: "2024-11-15", to: "2026-11-25" } });
    expect(rollingWindows(today).at(-1)?.end).toBe("2026-10-31");
    const missing = years.map((y) =>
      y.year === 2025 ? { ...y, benchmarks: { cdi: index([...twelve(1).slice(0, 5), n, ...twelve(1).slice(0, 6)]) } } : y,
    );
    const gaps = rollingWindows(samplePerformance({ years: missing, window: { from: "2024-11-15", to: "2026-11-30" } }));
    // Toda janela que passa por jun/2025 fica de fora.
    expect(gaps.map((w) => w.end)).toEqual(["2026-06-30", "2026-07-31", "2026-08-31", "2026-09-30", "2026-10-31", "2026-11-30"]);
  });

  it("sem série, nada", () => {
    expect(rollingWindows(samplePerformance({ window: null, points: [], years: [] }))).toEqual([]);
    expect(rollingWindows(samplePerformance())).toEqual([]);
  });
});

function windowOf(end: string, excess: number): RollingWindow {
  return { first: end.slice(0, 7), end, portfolio: 10 + excess, cdi: 10, excess };
}

describe("rollingTitle", () => {
  const ends = Array.from({ length: 12 }, (_, i) => `2026-${String(i + 1).padStart(2, "0")}-28`);

  it("conta as janelas acima do CDI; empate não conta", () => {
    const windows = ends.map((end, i) => windowOf(end, i < 9 ? 0.8 : i === 9 ? 0 : -0.4));
    expect(rollingTitle(windows)).toBe("Em 9 das últimas 12 janelas de 12 meses, a carteira rendeu acima do CDI");
    expect(rollingTitle(ends.map((end) => windowOf(end, 1)))).toBe(
      "Em todas as últimas 12 janelas de 12 meses, a carteira rendeu acima do CDI",
    );
    expect(rollingTitle(ends.map((end) => windowOf(end, -1)))).toBe(
      "Em nenhuma das últimas 12 janelas de 12 meses a carteira rendeu acima do CDI",
    );
  });

  it("sem 24 meses de série (12 janelas), sem conclusão", () => {
    expect(rollingTitle(ends.slice(0, 11).map((end) => windowOf(end, 1)))).toBe(
      "Rentabilidade em 12 meses contra o CDI, mês a mês",
    );
    expect(rollingTitle([])).toBe("Rentabilidade em 12 meses contra o CDI, mês a mês");
  });

  it("o fim do subtítulo diz de quando a quando", () => {
    expect(rollingRange([])).toBe("");
    expect(rollingRange([windowOf("2026-01-31", 1)])).toBe(": jan/2026");
    expect(rollingRange([windowOf("2025-12-31", 1), windowOf("2026-01-31", 1)])).toBe(", de dez/2025 a jan/2026");
  });
});

describe("rollingReading", () => {
  const ends = Array.from({ length: 12 }, (_, i) => `2026-${String(i + 1).padStart(2, "0")}-28`);

  it("em quantos períodos de 12 meses a carteira terminou acima do CDI e onde está o mais recente", () => {
    const windows = ends.map((end, i) => windowOf(end, i < 9 ? 0.8 : -0.57));
    expect(rollingReading(windows)).toBe(
      "Dos 12 períodos de 12 meses medidos, a carteira terminou acima do CDI em 9; no mais recente (dez/2026 a dez/2026), ficou 0,57% abaixo do CDI.",
    );
    expect(rollingReading(ends.map((end) => windowOf(end, 1)))).toMatch(
      /terminou acima do CDI em todos; no mais recente \(.*\), ficou 1,00% acima do CDI\.$/,
    );
    expect(rollingReading(ends.map((end, i) => windowOf(end, i === 11 ? 0 : -1)))).toMatch(
      /terminou acima do CDI em nenhum; no mais recente \(.*\), empatou com o CDI\.$/,
    );
  });

  it("com poucos períodos, só o mais recente, dizendo que ainda são poucos; com menos de dois, nada", () => {
    expect(rollingReading(ends.slice(0, 3).map((end) => windowOf(end, 2)))).toBe(
      "No período de 12 meses mais recente (mar/2026 a mar/2026), a carteira ficou 2,00% acima do CDI. Ainda são 3 períodos medidos: poucos para dizer se isso se repete.",
    );
    expect(rollingReading([windowOf("2026-01-31", 1)])).toBeNull();
    expect(rollingReading([])).toBeNull();
  });
});

describe("returnRange e bridgeLabel", () => {
  it("o fim do subtítulo da rentabilidade: de quando a quando", () => {
    expect(returnRange(samplePerformance({ window: YEAR }))).toBe(", de 25/11/2025 a 25/11/2026");
    expect(returnRange(samplePerformance({ window: null }))).toBe(", no período");
  });

  it("o nome do grupo da ponte segue o período do chip; sem base, desde o começo", () => {
    const bridge = { from: "2025-11-25", to: "2026-11-25", start_value: 1, contributions: 1, market: 1, income: 1, end_value: 3, invested: 2, gain: 1, income_total: 1 };
    expect(bridgeLabel(bridge, "12m")).toBe("Em 12 meses");
    expect(bridgeLabel(bridge, "ytd")).toBe("No ano");
    expect(bridgeLabel({ ...bridge, from: "2026-03-27" }, "12m")).toBe("Desde 27/03/2026");
    expect(bridgeLabel({ ...bridge, from: "2026-11-01" }, "month")).toBe("No mês");
    expect(bridgeLabel({ ...bridge, from: null }, "all")).toBe("Desde o começo");
  });
});

describe("attributionReading", () => {
  const money = createMoney(false);
  const hidden = createMoney(true);
  const lines = [
    { label: "Ações Nacionais", contribution: 4.1 },
    { label: "Renda Fixa", contribution: 3.6 },
    { label: "Criptomoedas", contribution: -0.9 },
  ];

  it("a rentabilidade e as contribuições em dinheiro de exemplo: o que cada R$ 100 virou e de onde veio o ganho", () => {
    expect(plain(attributionReading(lines, 6.8, "12m", YEAR, money) ?? "")).toBe(
      "Cada R$ 100,00 que estava na carteira no começo virou R$ 106,80 em 12 meses; dos R$ 6,80 de ganho, R$ 4,10 vieram de Ações Nacionais, e Criptomoedas tirou R$ 0,90.",
    );
    // Sem linha negativa, só quem trouxe.
    expect(plain(attributionReading(lines.slice(0, 2), 7.7, "12m", YEAR, money) ?? "")).toBe(
      "Cada R$ 100,00 que estava na carteira no começo virou R$ 107,70 em 12 meses; dos R$ 7,70 de ganho, R$ 4,10 vieram de Ações Nacionais.",
    );
  });

  it("na queda, quem mais tirou vem primeiro, e quem devolveu parte", () => {
    const down = [
      { label: "BTC", contribution: -4.2 },
      { label: "ITSA4", contribution: 1.1 },
    ];
    expect(plain(attributionReading(down, -3.1, "12m", YEAR, money) ?? "")).toBe(
      "Cada R$ 100,00 que estava na carteira no começo virou R$ 96,90 em 12 meses; BTC tirou R$ 4,20, e ITSA4 devolveu R$ 1,10.",
    );
    expect(plain(attributionReading([{ label: "BTC", contribution: -2 }], -2, "all", YEAR, money) ?? "")).toBe(
      "Cada R$ 100,00 que estava na carteira no começo virou R$ 98,00 desde 25/11/2025; BTC tirou R$ 2,00.",
    );
  });

  it("com o olho fechado sai em percentual e pontos, sem R$", () => {
    expect(attributionReading(lines, 6.8, "12m", YEAR, hidden)).toBe(
      "A carteira rendeu 6,80% em 12 meses; 4,10 p.p. vieram de Ações Nacionais, e Criptomoedas tirou 0,90 p.p.",
    );
    expect(attributionReading([{ label: "BTC", contribution: -2 }], -2, "12m", YEAR, hidden)).toBe(
      "A carteira caiu 2,00% em 12 meses; BTC tirou 2,00 p.p.",
    );
  });

  it("sem quem trouxe (ou sem quem tirou, na queda), só o que a carteira fez; sem linha ou sem dia medido, nada", () => {
    expect(plain(attributionReading([{ label: "A", contribution: 0 }], 0, "12m", YEAR, money) ?? "")).toBe(
      "Cada R$ 100,00 que estava na carteira no começo virou R$ 100,00 em 12 meses.",
    );
    expect(plain(attributionReading([{ label: "A", contribution: 0.001 }], -0.2, "12m", YEAR, money) ?? "")).toBe(
      "Cada R$ 100,00 que estava na carteira no começo virou R$ 99,80 em 12 meses.",
    );
    expect(attributionReading([], 5, "12m", YEAR, money)).toBeNull();
    expect(attributionReading(lines, null, "12m", YEAR, money)).toBeNull();
    expect(attributionReading(lines, 5, "12m", null, money)).toBeNull();
    expect(attributionReading(lines, 5, "12m", { from: "2026-11-25", to: "2026-11-25" }, money)).toBeNull();
  });
});

function worthOf(points: Array<[string, number, number, number]>, from: string | null): NetWorth {
  return sampleNetWorth({
    points: points.map(([date, invested, gain, income]) => ({
      date,
      market_value: invested + gain,
      invested,
      gain,
      income,
      partial: false,
    })),
    summary: {
      from,
      to: points.at(-1)?.[0] ?? "",
      start_value: 0,
      contributions: 0,
      market: 0,
      income: 0,
      end_value: 0,
      invested: 0,
      gain: 0,
      income_total: 0,
    },
  });
}

describe("bridgeMonths", () => {
  it("com base: a diferença entre o último dia de cada mês e o do mês anterior", () => {
    const worth = worthOf(
      [
        ["2025-11-25", 1000, 0, 0],
        ["2025-11-30", 1500, 20, 0],
        ["2025-12-31", 2000, 10, 5],
        // Mês com resgate maior que o aporte: aporte negativo.
        ["2026-01-15", 1200, 40, 5],
        ["2026-01-20", 1200, 45, 8],
      ],
      "2025-11-25",
    );
    const months = bridgeMonths(worth);
    expect(months.map((m) => m.month)).toEqual(["2025-11", "2025-12", "2026-01"]);
    expect(months[0]).toMatchObject({ from: "2025-11-30", to: "2025-11-30", partial: true, contributions: 500, market: 20, income: 0, total: 520 });
    expect(months[1]).toMatchObject({ partial: false, contributions: 500, market: -10, income: 5, total: 495 });
    expect(months[2]).toMatchObject({ partial: true, contributions: -800, market: 35, income: 3, total: -762 });
    // Os meses somam a ponte do período.
    expect(months.reduce((a, m) => a + m.contributions, 0)).toBe(200);
    expect(months.reduce((a, m) => a + m.market, 0)).toBe(45);
  });

  it("sem base (o período começa do zero), o primeiro mês parte do zero; sem pontos, nada", () => {
    const months = bridgeMonths(worthOf([["2026-03-01", 1000, 0, 0], ["2026-03-31", 1000, 30, 2]], null));
    expect(months).toHaveLength(1);
    expect(months[0]).toMatchObject({ partial: false, contributions: 1000, market: 30, income: 2, total: 1032 });
    expect(bridgeMonths(sampleNetWorth({ points: [] }))).toEqual([]);
  });
});

describe("bridgeTitle", () => {
  const money = createMoney(false);
  const month = (contributions: number, market: number) => ({
    month: "2026-01",
    from: "2026-01-01",
    to: "2026-01-31",
    partial: false,
    contributions,
    market,
    income: 0,
    total: contributions + market,
  });
  const bridge = { ...(sampleNetWorth().summary as NonNullable<NetWorth["summary"]>), from: YEAR.from, to: YEAR.to };

  it("o aporte e o mercado somados, e em quantos meses o mercado passou do aporte", () => {
    const months = [month(1500, 2000), month(1500, -300), month(1500, 1600), month(1500, 900)];
    expect(plain(bridgeTitle(months, bridge, "12m", money))).toBe(
      "Em 12 meses, o aporte somou R$ 6 mil e o mercado somou R$ 4,2 mil; o mercado passou do aporte em 2 de 4 meses",
    );
  });

  it("retirada, queda, mercado parado e nenhum mês acima do aporte, pelo nome", () => {
    expect(plain(bridgeTitle([month(-4000, -500)], bridge, "12m", money))).toBe(
      "Em 12 meses, as retiradas passaram dos aportes em R$ 4 mil e o mercado tirou R$ 500,00; o mercado passou do aporte em 1 de 1 mês",
    );
    expect(plain(bridgeTitle([month(0, 0), month(100, 0)], null, "all", money))).toBe(
      "Desde o começo, o aporte somou R$ 100,00 e o mercado ficou parado; o mercado não passou do aporte em nenhum mês",
    );
    expect(plain(bridgeTitle([month(0, 0)], bridge, "12m", money))).toBe(
      "Em 12 meses, não houve aporte e o mercado ficou parado; o mercado não passou do aporte em nenhum mês",
    );
  });

  it("olho fechado ou sem mês: só o que o gráfico é", () => {
    expect(bridgeTitle([month(1500, 2000)], bridge, "12m", createMoney(true))).toBe(
      "Aporte, mercado e proventos, mês a mês, em 12 meses",
    );
    expect(bridgeTitle([], null, "12m", money)).toBe("Aporte, mercado e proventos, mês a mês, desde o começo");
  });
});

describe("attributionTitle", () => {
  const lines = [
    { label: "Ações Nacionais", contribution: 4.1 },
    { label: "Renda Fixa", contribution: 3.6 },
    { label: "Criptomoedas", contribution: -0.9 },
  ];

  it("quem mais trouxe, do total da carteira; quem mais tirou, a partir do limite", () => {
    expect(attributionTitle(lines, 6.8, "12m", YEAR, TITLE_NEGATIVE_PP.classes)).toBe(
      "Ações Nacionais trouxe 4,10 p.p. dos 6,80% da carteira em 12 meses; Criptomoedas tirou 0,90 p.p.",
    );
    const small = lines.map((l) => (l.contribution < 0 ? { ...l, contribution: -0.3 } : l));
    expect(attributionTitle(small, 7.4, "12m", YEAR, TITLE_NEGATIVE_PP.classes)).toBe(
      "Ações Nacionais trouxe 4,10 p.p. dos 7,40% da carteira em 12 meses",
    );
    expect(attributionTitle(small, 7.4, "12m", YEAR, TITLE_NEGATIVE_PP.assets)).toBe(
      "Ações Nacionais trouxe 4,10 p.p. dos 7,40% da carteira em 12 meses; Criptomoedas tirou 0,30 p.p.",
    );
  });

  it("na queda, a queda e quem mais tirou primeiro", () => {
    const down = [
      { label: "BTC", contribution: -4.2 },
      { label: "ITSA4", contribution: 1.1 },
    ];
    expect(attributionTitle(down, -3.1, "12m", YEAR, 0.1)).toBe(
      "A carteira caiu 3,10% em 12 meses; BTC tirou 4,20 p.p.; ITSA4 trouxe 1,10 p.p.",
    );
    expect(attributionTitle([{ label: "BTC", contribution: -2 }], -2, "all", YEAR, 0.1)).toBe(
      "A carteira caiu 2,00% desde 25/11/2025; BTC tirou 2,00 p.p.",
    );
  });

  it("sem linha, sem dia medido ou sem quem trouxe: só o que o gráfico é", () => {
    expect(attributionTitle([], 1, "12m", YEAR, 0.5)).toBe("De onde veio a rentabilidade em 12 meses");
    expect(attributionTitle(lines, null, "12m", YEAR, 0.5)).toBe("De onde veio a rentabilidade em 12 meses");
    expect(attributionTitle(lines, 1, "12m", { from: "2026-11-25", to: "2026-11-25" }, 0.5)).toBe(
      "De onde veio a rentabilidade desde 25/11/2026",
    );
    expect(attributionTitle([{ label: "Renda Fixa", contribution: 0 }], 0, "12m", YEAR, 0.5)).toBe(
      "De onde veio a rentabilidade em 12 meses",
    );
    // Na queda sem ninguém que tirou (arredondamento), só a queda.
    expect(attributionTitle([{ label: "Renda Fixa", contribution: 0 }], -1, "12m", YEAR, 0.5)).toBe(
      "A carteira caiu 1,00% em 12 meses",
    );
  });
});

function asset(i: number, contribution: number): AssetAttribution {
  return {
    asset_id: `a-${i}`,
    label: `ATV${i}`,
    asset_class: "br_stocks",
    contribution_pp: contribution,
    return_percent: contribution,
    average_weight_percent: 4,
    from: YEAR.from,
    to: YEAR.to,
  };
}

describe("assetBars", () => {
  it("os que mais trouxeram e os que mais tiraram com barra própria; os outros somados no meio", () => {
    const assets = [
      ...Array.from({ length: 14 }, (_, i) => asset(i, 1 + i * 0.1)),
      ...Array.from({ length: 12 }, (_, i) => asset(100 + i, -(0.05 + i * 0.1))),
    ];
    const rows = assetBars(assets, YEAR, false);
    expect(rows).toHaveLength(BARS_PER_SIDE * 2 + 1);
    expect(rows[0]?.label).toBe("ATV13");
    const rest = rows[BARS_PER_SIDE];
    expect(rest?.rest).toBe(true);
    // Os quatro menores de cima (1,0 a 1,3) e os dois de baixo mais perto do zero (−0,05 e −0,15).
    expect(rest?.label).toBe("Outros 6");
    expect(rest?.value).toBeCloseTo(1 + 1.1 + 1.2 + 1.3 - 0.05 - 0.15, 10);
    expect(rows.at(-1)?.label).toBe("ATV111");
    // A soma das barras é a soma de todos.
    const all = assets.reduce((a, x) => a + x.contribution_pp, 0);
    expect(rows.reduce((a, r) => a + r.value, 0)).toBeCloseTo(all, 6);
    // Poucos ativos: todos com barra, sem "outros".
    expect(assetBars([asset(1, 1), asset(2, -1)], YEAR, false).map((r) => r.label)).toEqual(["ATV1", "ATV2"]);
  });

  it("a nota de quem entrou, saiu ou só recebeu provento no período", () => {
    expect(partialNote({ ...asset(1, 1), from: "2026-03-10" }, YEAR, true)).toBe("desde 10/03/2026");
    expect(partialNote({ ...asset(1, 1), to: "2026-03-10" }, YEAR, false)).toBe("até 10/03");
    expect(partialNote({ ...asset(1, 1), from: null, to: null }, YEAR, false)).toBe("só proventos");
    expect(partialNote(asset(1, 1), YEAR, false)).toBeNull();
  });
});
