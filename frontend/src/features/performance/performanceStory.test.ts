import { describe, expect, it } from "vitest";
import { samplePerformance } from "../../test/performanceHandlers";
import { periodPhrase, returnSubtitle, returnTitle } from "./performanceStory";

const YEAR = { from: "2025-11-25", to: "2026-11-25" };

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

describe("returnSubtitle", () => {
  it("diz o que o gráfico mede e de quando a quando", () => {
    expect(returnSubtitle(samplePerformance({ window: YEAR }))).toBe("Rentabilidade acumulada, de 25/11/2025 a 25/11/2026");
    expect(returnSubtitle(samplePerformance({ window: null }))).toBe("Rentabilidade acumulada no período");
  });
});
