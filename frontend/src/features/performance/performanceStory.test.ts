import { describe, expect, it } from "vitest";
import type { ClassPerformance, NetWorthBridge } from "../../api/performanceTypes";
import { createMoney } from "../../lib/money";
import { sampleClasses, samplePerformance } from "../../test/performanceHandlers";
import {
  classesTitle,
  excessOver,
  marketTitle,
  monthsTitle,
  periodLabel,
  periodPhrase,
  returnAnswer,
  returnSubtitle,
  returnTitle,
} from "./performanceStory";

const YEAR = { from: "2025-11-25", to: "2026-11-25" };

/** O Intl escreve o espaço inseparável entre "R$" e o número (e antes de "mil"). */
const plain = (text: string) => text.replaceAll(" ", " ");

describe("periodPhrase", () => {
  it("diz o período quando a série cobre a janela inteira", () => {
    expect(periodPhrase("12m", YEAR)).toBe("em 12 meses");
    expect(periodPhrase("month", { from: "2026-10-31", to: "2026-11-25" })).toBe("no mês");
    expect(periodPhrase("ytd", { from: "2025-12-30", to: "2026-11-25" })).toBe("no ano");
    expect(periodPhrase("2y", { from: "2024-11-25", to: "2026-11-25" })).toBe("em 2 anos");
    expect(periodPhrase("5y", { from: "2021-11-24", to: "2026-11-25" })).toBe("em 5 anos");
  });

  it("diz desde quando, se a série é mais nova que o período, e em Tudo", () => {
    expect(periodPhrase("12m", { from: "2026-03-27", to: "2026-11-25" })).toBe("desde 27/03/2026");
    expect(periodPhrase("month", { from: "2026-11-10", to: "2026-11-25" })).toBe("desde 10/11/2026");
    expect(periodPhrase("all", YEAR)).toBe("desde 25/11/2025");
  });

  it("sem janela, a frase do período", () => {
    expect(periodPhrase("12m", null)).toBe("em 12 meses");
    expect(periodPhrase("all", null)).toBe("desde o início");
  });

  it("o mês mais curto não confunde a conta de 12 meses atrás", () => {
    expect(periodPhrase("12m", { from: "2025-02-28", to: "2026-02-28" })).toBe("em 12 meses");
  });
});

describe("periodLabel", () => {
  it("o rótulo do primeiro número segue o chip", () => {
    expect(periodLabel("month")).toBe("No mês");
    expect(periodLabel("ytd")).toBe("No ano");
    expect(periodLabel("12m")).toBe("Em 12 meses");
    expect(periodLabel("2y")).toBe("Em 2 anos");
    expect(periodLabel("5y")).toBe("Em 5 anos");
    expect(periodLabel("all")).toBe("Desde o início");
  });
});

describe("excessOver", () => {
  it("é a diferença composta, não a subtração", () => {
    expect(excessOver(13.95, 14.6)).toBeCloseTo(-0.5672, 3);
    expect(excessOver(17.2, 14.6)).toBeCloseTo(2.2688, 3);
    expect(excessOver(5, 5)).toBeCloseTo(0, 9);
  });

  it("sem um dos dois, ou com a referência que perdeu tudo, não compara", () => {
    expect(excessOver(null, 14.6)).toBeNull();
    expect(excessOver(13.95, undefined)).toBeNull();
    expect(excessOver(10, -100)).toBeNull();
    expect(excessOver(Number.NaN, 1)).toBeNull();
  });
});

describe("returnTitle", () => {
  const perf = (returnPercent: number | null, cdi: number | null) =>
    samplePerformance({
      window: YEAR,
      return_percent: returnPercent,
      benchmarks: [{ code: "cdi", label: "CDI", return_percent: cdi, as_of: "2026-11-25" }],
    });

  it("diz quanto a carteira rendeu em percentual do CDI", () => {
    expect(returnTitle(perf(13.95, 14.6), "12m")).toBe("A carteira rendeu 96% do CDI em 12 meses");
    expect(returnTitle(perf(17.2, 14.6), "12m")).toBe("A carteira rendeu 118% do CDI em 12 meses");
  });

  it("sem CDI que subiu, o fato sem a razão", () => {
    expect(returnTitle(perf(3.1, null), "12m")).toBe("A carteira rendeu +3,10% em 12 meses");
    expect(returnTitle(perf(3.1, 0), "12m")).toBe("A carteira rendeu +3,10% em 12 meses");
  });

  it("no negativo, a queda com o CDI ao lado", () => {
    expect(returnTitle(perf(-2.5, 14.6), "12m")).toBe("A carteira caiu 2,50% em 12 meses; o CDI rendeu +14,60%");
    expect(returnTitle(perf(-2.5, null), "12m")).toBe("A carteira caiu 2,50% em 12 meses");
  });

  it("sem rentabilidade, um título que só diz o que é", () => {
    expect(returnTitle(perf(null, 14.6), "12m")).toBe("Rentabilidade da carteira em 12 meses");
  });

  it("nunca aconselha", () => {
    const titles = [perf(13.95, 14.6), perf(-2.5, 14.6), perf(17.2, 14.6)].map((p) => returnTitle(p, "12m"));
    for (const title of titles) expect(title).not.toMatch(/compr|vend|oportunidade|hora de|barat|car[oa]\b/i);
  });
});

describe("returnAnswer", () => {
  const perf = (returnPercent: number | null, cdi: number | null, window: { from: string; to: string } | null = YEAR) =>
    samplePerformance({
      window,
      return_percent: returnPercent,
      benchmarks: [{ code: "cdi", label: "CDI", return_percent: cdi, as_of: "2026-11-25" }],
    });

  it("a resposta da tela: a razão do CDI e os dois números, pela mesma regra do título", () => {
    expect(returnAnswer(perf(13.95, 14.6), "12m")).toBe("Em 12 meses, a carteira rendeu 96% do CDI: +13,95% contra +14,60%.");
    expect(returnAnswer(perf(4.1, 3.2, { from: "2025-12-31", to: "2026-11-25" }), "ytd")).toBe(
      "No ano, a carteira rendeu 128% do CDI: +4,10% contra +3,20%.",
    );
    expect(returnAnswer(perf(1.2, 0.1, { from: "2026-03-27", to: "2026-11-25" }), "12m")).toBe(
      "Desde 27/03/2026, a carteira rendeu 1.200% do CDI: +1,20% contra +0,10%.",
    );
  });

  it("no negativo, a queda com o CDI ao lado; sem CDI que subiu, o fato", () => {
    expect(returnAnswer(perf(-2.5, 14.6), "12m")).toBe("Em 12 meses, a carteira caiu 2,50%; o CDI rendeu +14,60%.");
    expect(returnAnswer(perf(-2.5, null), "12m")).toBe("Em 12 meses, a carteira caiu 2,50%.");
    expect(returnAnswer(perf(3.1, null), "12m")).toBe("Em 12 meses, a carteira rendeu +3,10%.");
    expect(returnAnswer(perf(3.1, 0), "12m")).toBe("Em 12 meses, a carteira rendeu +3,10%; o CDI, 0,00%.");
  });

  it("sem dois fechamentos, sem resposta inventada", () => {
    expect(returnAnswer(perf(null, 14.6), "12m")).toBeNull();
    expect(returnAnswer(perf(0, null, { from: "2026-11-25", to: "2026-11-25" }), "12m")).toBeNull();
    expect(returnAnswer(perf(1, 1, null), "12m")).toBeNull();
  });
});

describe("returnSubtitle", () => {
  it("diz o que o gráfico mede e de quando a quando", () => {
    expect(returnSubtitle(samplePerformance({ window: YEAR }))).toBe("Rentabilidade acumulada, de 25/11/2025 a 25/11/2026");
    expect(returnSubtitle(samplePerformance({ window: null }))).toBe("Rentabilidade acumulada no período");
  });
});

describe("marketTitle", () => {
  const visible = createMoney(false);
  const bridge = (over: Partial<NetWorthBridge> = {}): NetWorthBridge => ({
    from: "2025-11-25",
    to: "2026-11-25",
    start_value: 90_000,
    contributions: 18_000,
    market: 8_640,
    income: 1_533,
    end_value: 116_640,
    invested: 108_000,
    gain: 8_640,
    income_total: 1_533,
    ...over,
  });

  it("o que o mercado somou aos aportes do período", () => {
    expect(plain(marketTitle(bridge(), "12m", visible))).toBe("O mercado somou R$ 8,6 mil aos R$ 18 mil aportados em 12 meses");
  });

  it("na baixa, o que o mercado tirou; sem base, desde o começo", () => {
    expect(plain(marketTitle(bridge({ from: null, market: -10, contributions: 1500 }), "all", visible))).toBe(
      "O mercado tirou R$ 10,00 dos R$ 1,5 mil aportados desde o começo",
    );
  });

  it("com retirada no período, ela é dita; sem aporte nem retirada, só o mercado", () => {
    expect(plain(marketTitle(bridge({ from: "2025-12-31", contributions: -200, market: 690 }), "ytd", visible))).toBe(
      "O mercado somou R$ 690,00, com R$ 200,00 retirados no ano",
    );
    expect(plain(marketTitle(bridge({ contributions: 0 }), "12m", visible))).toBe("O mercado somou R$ 8,6 mil em 12 meses");
  });

  it("mercado parado: diz isso", () => {
    expect(marketTitle(bridge({ market: 0 }), "12m", visible)).toBe("O mercado não mexeu no patrimônio em 12 meses");
  });

  it("com o olho fechado (ou sem ponte), nem valor nem sentido: só o que o gráfico é", () => {
    const hidden = marketTitle(bridge(), "12m", createMoney(true));
    expect(hidden).toBe("Patrimônio × aportado em 12 meses");
    expect(hidden).not.toMatch(/somou|tirou|R\$/);
    expect(marketTitle(null, "12m", visible)).toBe("Patrimônio × aportado desde o começo");
  });

  it("nunca aconselha", () => {
    for (const market of [8640, -3000]) {
      expect(marketTitle(bridge({ market }), "12m", visible)).not.toMatch(/compr|vend|oportunidade|hora de|barat/i);
    }
  });
});

describe("classesTitle", () => {
  const row = (
    assetClass: ClassPerformance["asset_class"],
    returnPercent: number,
    index: { label: string; value: number | null } | null,
  ): ClassPerformance => ({
    asset_class: assetClass,
    market_value: 1000,
    weight_percent: 25,
    return_percent: returnPercent,
    from: YEAR.from,
    to: YEAR.to,
    full_window: true,
    benchmark: index && { code: "ifix", label: index.label, return_percent: index.value, as_of: YEAR.to },
  });
  const data = (classes: ClassPerformance[]) => sampleClasses({ window: YEAR, classes });
  const stocks = row("br_stocks", 9.83, { label: "Ibovespa", value: 7.42 });
  const reits = row("br_reits", 11.63, { label: "IFIX", value: 8.12 });
  const fixed = row("fixed_income", 12.43, { label: "CDI", value: 12.94 });
  // A única classe sem índice no Prumo.
  const foreignBonds = row("intl_fixed_income", 4.1, null);

  it("quantas das classes com índice renderam acima dele", () => {
    expect(classesTitle(data([stocks, reits, fixed, foreignBonds]), "12m")).toBe(
      "2 de 3 classes renderam acima do índice delas em 12 meses",
    );
    expect(classesTitle(data([stocks, fixed, row("br_reits", 1, { label: "IFIX", value: 8 })]), "12m")).toBe(
      "1 de 3 classes rendeu acima do índice dela em 12 meses",
    );
  });

  it("todas ou nenhuma", () => {
    expect(classesTitle(data([stocks, reits]), "12m")).toBe("As 2 classes renderam acima do índice delas em 12 meses");
    const down = [row("br_stocks", 5, { label: "Ibovespa", value: 7 }), fixed];
    expect(classesTitle(data(down), "12m")).toBe("Nenhuma das 2 classes rendeu acima do índice dela em 12 meses");
  });

  it("os índices de fora vão pelo nome, em reais", () => {
    const usStocks = row("intl_stocks", 18.2, { label: "S&P 500 em reais", value: 21.4 });
    expect(classesTitle(data([usStocks, foreignBonds]), "12m")).toBe(
      "Ações Internacionais rendeu abaixo do S&P 500 em reais em 12 meses",
    );
    const bitcoin = row("crypto", 40.5, { label: "Bitcoin em reais", value: 35.1 });
    expect(classesTitle(data([bitcoin]), "12m")).toBe("Criptomoedas rendeu acima do Bitcoin em reais em 12 meses");
    expect(classesTitle(data([usStocks, bitcoin, stocks]), "12m")).toBe(
      "2 de 3 classes renderam acima do índice delas em 12 meses",
    );
  });

  it("com uma classe só, ela e o índice pelo nome", () => {
    expect(classesTitle(data([fixed, foreignBonds]), "12m")).toBe("Renda Fixa rendeu abaixo do CDI em 12 meses");
    expect(classesTitle(data([row("br_reits", 2, { label: "IFIX", value: 1 })]), "12m")).toBe(
      "Fundos Imobiliários rendeu acima do IFIX em 12 meses",
    );
    expect(classesTitle(data([row("br_reits", 2, { label: "IFIX", value: 2 })]), "12m")).toBe(
      "Fundos Imobiliários rendeu igual ao IFIX em 12 meses",
    );
  });

  it("sem índice com dado, só o que o painel é", () => {
    expect(classesTitle(data([foreignBonds, row("br_stocks", 3, { label: "Ibovespa", value: null })]), "12m")).toBe(
      "Rentabilidade por classe em 12 meses",
    );
    expect(classesTitle(sampleClasses({ window: null, classes: [] }), "ytd")).toBe("Rentabilidade por classe no ano");
  });
});

describe("monthsTitle", () => {
  it("em quantos meses a carteira ficou acima do índice escolhido", () => {
    const perf = samplePerformance();
    expect(monthsTitle(perf, "cdi")).toBe("A carteira ficou acima do CDI em 1 de 3 meses");
    expect(monthsTitle(perf, "ifix")).toBe("A carteira ficou acima do IFIX em 3 de 4 meses");
  });

  it("um mês só, nenhum mês com dado e nenhum índice", () => {
    const perf = samplePerformance();
    perf.months_summary = {
      ...perf.months_summary,
      versus: [
        { code: "cdi", label: "CDI", above: 1, compared: 1 },
        { code: "ipca", label: "IPCA", above: 0, compared: 0 },
      ],
    };
    expect(monthsTitle(perf, "cdi")).toBe("A carteira ficou acima do CDI em 1 de 1 mês");
    expect(monthsTitle(perf, "ipca")).toBe("Ainda não há mês com o IPCA para comparar");
    expect(monthsTitle(perf, null)).toBe("Ano a ano");
  });
});
