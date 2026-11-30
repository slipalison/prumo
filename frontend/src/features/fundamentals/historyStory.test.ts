import { describe, expect, it } from "vitest";
import { sampleHoldingDiscount } from "../../test/fundamentalsHistoryHandlers";
import { COMPANY_INDICATORS, FUND_INDICATORS, holdingTitle, indicatorTitle, trend, type YearValue } from "./historyStory";

function pick<T extends { id: string }>(list: readonly T[], id: string): T {
  const found = list.find((i) => i.id === id);
  if (!found) throw new Error(`sem o indicador ${id}`);
  return found;
}

const profit = pick(COMPANY_INDICATORS, "net_income");
const margin = pick(COMPANY_INDICATORS, "net_margin");
const dividends = pick(FUND_INDICATORS, "dividends_per_share");

const series = (start: number, values: Array<number | null>): YearValue[] => values.map((value, i) => ({ year: start + i, value }));

describe("o título-conclusão de um indicador ano a ano", () => {
  it("conta em quantos dos últimos cinco anos o número subiu", () => {
    expect(indicatorTitle(profit, series(2019, [10, 11, 12, 11, 13, 14]))).toBe("O lucro cresceu em 4 dos últimos 5 anos");
    expect(indicatorTitle(margin, series(2019, [0.1, 0.12, 0.11, 0.13, 0.12, 0.14]))).toBe("A margem líquida subiu em 3 dos últimos 5 anos");
  });

  it("olha só os cinco últimos pares de anos", () => {
    // 2010 a 2020: as altas antes de 2015 não entram.
    expect(trend(series(2010, [1, 2, 3, 4, 5, 6, 5, 4, 3, 2, 1]))).toEqual({ up: 0, compared: 5, last: 2020 });
  });

  it("diz 'em cada um' e 'em nenhum'", () => {
    expect(indicatorTitle(profit, series(2021, [1, 2, 3, 4, 5]))).toBe("O lucro cresceu em cada um dos últimos 4 anos");
    expect(indicatorTitle(margin, series(2021, [0.5, 0.4, 0.3]))).toBe("A margem líquida não subiu em nenhum dos últimos 2 anos");
  });

  it("com um par só, diz os dois anos", () => {
    expect(indicatorTitle(dividends, series(2024, [8, 9]))).toBe("O rendimento por cota cresceu em 2025 contra 2024");
    expect(indicatorTitle(dividends, series(2024, [9, 8]))).toBe("O rendimento por cota não cresceu em 2025 contra 2024");
  });

  it("prejuízo menor não é lucro maior", () => {
    expect(indicatorTitle(profit, series(2023, [-10, -5, 3]))).toBe("O lucro cresceu em 1 dos últimos 2 anos");
    // Na razão (margem), a alta de −10% para −5% é alta.
    expect(indicatorTitle(margin, series(2023, [-0.1, -0.05, -0.02]))).toBe("A margem líquida subiu em cada um dos últimos 2 anos");
  });

  it("ano sem número quebra o par, e sem par não há conclusão", () => {
    expect(indicatorTitle(profit, series(2021, [1, null, 3, 4]))).toBe("O lucro cresceu em 2024 contra 2023");
    expect(indicatorTitle(profit, series(2021, [1, null, 3]))).toBe("Lucro líquido por ano");
    expect(indicatorTitle(profit, [])).toBe("Lucro líquido por ano");
    // Anos fora de ordem e com buraco no calendário.
    expect(trend([{ year: 2025, value: 2 }, { year: 2022, value: 1 }])).toBeNull();
  });
});

describe("o título do desconto de holding", () => {
  it("diz quanto a holding vale menos ou mais que as participações", () => {
    expect(holdingTitle(sampleHoldingDiscount())).toBe("A holding vale 20,0% menos que as participações listadas");
    expect(holdingTitle(sampleHoldingDiscount({ discount: -0.052 }))).toBe("A holding vale 5,2% mais que as participações listadas");
    expect(holdingTitle(sampleHoldingDiscount({ discount: 0.0001 }))).toBe("A holding vale o mesmo que as participações listadas");
  });

  it("sem a conta, só o nome do painel", () => {
    expect(holdingTitle(sampleHoldingDiscount({ discount: null, gap: "incomplete_stakes" }))).toBe("Desconto de holding");
    expect(holdingTitle(null)).toBe("Desconto de holding");
  });
});
