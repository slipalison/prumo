import { describe, expect, it } from "vitest";
import type { Follow, MarketAsset } from "../../api/marketTypes";
import { formatBRL } from "../../lib/format";
import { createMoney, MASK_BRL } from "../../lib/money";
import { assetSummary, followsSummary, hasCriteria, screenerSubtitle, screenerTitle } from "./marketStory";
import { fromCriterion, formatIndicator, gapText, toCriterion, criterionUnit } from "./marketText";

const money = createMoney(false);

function asset(overrides: Partial<MarketAsset> = {}, change: number | null = 0.05): MarketAsset {
  return {
    symbol: "FORT3",
    kind: "stock",
    name: "FORTE",
    issuer: "FORT",
    sector: null,
    subsector: null,
    segment: null,
    price: 42,
    price_date: "2026-11-30",
    liquidity: 1_500_000,
    sessions: 30,
    values: {},
    gaps: {},
    judicial_recovery: null,
    followed: false,
    in_portfolio: false,
    isin: "BRFORTACNOR1",
    asset_id: null,
    computed_at: null,
    now: { price: 42, source: "close", as_of: "2026-11-30T20:00:00Z", previous_close: 40, previous_date: null, day_change: change },
    ...overrides,
  };
}

const follow = (change: number | null): Follow => ({ symbol: "X", followed_at: "2026-11-30T12:00:00Z", asset: asset({}, change) });

describe("marketStory", () => {
  it("conta quantos passam nos critérios, sem ordenar por melhor", () => {
    const none = { universe: "stocks" as const };
    expect(hasCriteria(none)).toBe(false);
    expect(screenerTitle(361, 361, "stocks", none)).toBe("361 ações negociadas nos últimos pregões");
    expect(screenerTitle(1, 1, "funds", { universe: "funds" })).toBe("1 FII negociado nos últimos pregões");
    const dy = { universe: "stocks" as const, ranges: { dividend_yield: { min: 0.06 } } };
    expect(hasCriteria(dy)).toBe(true);
    expect(screenerTitle(32, 361, "stocks", dy)).toBe("32 de 361 ações passam nos seus critérios");
    expect(screenerTitle(1, 361, "stocks", dy)).toBe("1 de 361 ações passa nos seus critérios");
    expect(screenerTitle(0, 278, "funds", { universe: "funds", sectors: ["Papel"] })).toBe("Nenhum dos 278 FIIs passa nos seus critérios");
    expect(screenerTitle(0, 361, "stocks", dy)).toBe("Nenhuma das 361 ações passa nos seus critérios");
    expect(screenerTitle(0, 0, "stocks", none)).toBe("Nenhuma ação na tabela ainda");
    expect(hasCriteria({ universe: "stocks", ranges: { roe: { min: null, max: null } } })).toBe(false);
    expect(hasCriteria({ universe: "stocks", exclude_judicial_recovery: true })).toBe(true);
    expect(screenerSubtitle("2026-11-27")).toContain("Fechamento de 27/11/2026");
    expect(screenerSubtitle(null)).toContain("último pregão lido");
  });

  it("resume os seguidos pelo sentido do dia", () => {
    expect(followsSummary([])).toContain("ainda não segue");
    expect(followsSummary([follow(0.01), follow(0.02), follow(-0.01)])).toBe("Você segue 3 ativos: 2 subiram e 1 caiu no último pregão.");
    expect(followsSummary([follow(0)])).toBe("Você segue 1 ativo: 1 ficou estável no último pregão.");
    expect(followsSummary([follow(-0.01), follow(-0.02), follow(0)])).toBe("Você segue 3 ativos: 2 caíram e 1 ficou estável no último pregão.");
    expect(followsSummary([follow(null), { symbol: "Y", followed_at: "", asset: null }])).toBe("Você segue 2 ativos.");
  });

  it("diz o preço e a variação do ativo, com o R$ pelo olho", () => {
    expect(assetSummary(asset(), money)).toBe(`FORT3 está a ${formatBRL(42)} (fechamento de 30/11/2026), +5,00% sobre o fechamento anterior.`);
    const live = asset({ now: { price: 43, source: "live", as_of: "", previous_close: 40, previous_date: "2026-11-27", day_change: 0.075 } });
    expect(assetSummary(live, money)).toBe(`FORT3 está a ${formatBRL(43)}, +7,50% sobre o fechamento de 27/11/2026.`);
    expect(assetSummary(asset({}, null), createMoney(true))).toBe(`FORT3 está a ${MASK_BRL}.`);
  });

  it("escreve e converte os indicadores", () => {
    expect(formatIndicator("dividend_yield", 0.0612, money)).toBe("6,12%");
    expect(formatIndicator("earnings_cagr", -0.032, money)).toBe("−3,2% a.a.");
    expect(formatIndicator("price_to_earnings", 8.25, money)).toBe("8,25×");
    expect(formatIndicator("price", 42, money)).toBe(formatBRL(42));
    expect(formatIndicator("market_cap", 4_200_000_000, createMoney(true))).toBe(MASK_BRL);
    expect(toCriterion("roe", 15)).toBeCloseTo(0.15);
    expect(fromCriterion("roe", 0.15)).toBe(15);
    expect(toCriterion("price_to_book", 1)).toBe(1);
    expect(fromCriterion("liquidity", 100000)).toBe(100000);
    expect(criterionUnit("vacancy")).toBe("%");
    expect(criterionUnit("net_debt_to_ebitda")).toBe("×");
    expect(criterionUnit("liquidity")).toBe("R$");
    expect(gapText("unit")).toContain("cesta");
    expect(gapText("holding")).toContain("holding");
    expect(gapText("algo_novo")).toBe("sem número");
    expect(gapText(null)).toBe("sem número");
  });
});
