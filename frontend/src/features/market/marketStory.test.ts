import { describe, expect, it } from "vitest";
import type { Follow, MarketAsset } from "../../api/marketTypes";
import type { SessionState } from "../../api/movementTypes";
import { formatBRL } from "../../lib/format";
import { createMoney, MASK_BRL } from "../../lib/money";
import { followsDay, priceLabel } from "./followDay";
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

/** Um seguido com o preço de um dia, às 14h30 em Brasília. */
function follow(symbol: string, change: number | null, day: string): Follow {
  const { now, ...rest } = asset({ symbol }, change);
  return { symbol, followed_at: "2026-11-30T12:00:00Z", asset: { ...rest, now: { ...now, source: "live", as_of: `${day}T17:30:00Z` } } };
}

const FRIDAY = "2026-12-18";
const OPEN: SessionState = { state: "open", today: "2026-12-23", closure: null, last_session: "2026-12-22", computing: null };
const TODAY = OPEN.today;
const CLOSED: SessionState = { ...OPEN, state: "awaiting_file" };
const SATURDAY: SessionState = { ...OPEN, state: "idle", today: "2026-12-19", closure: "weekend", last_session: FRIDAY };

/** `up` que sobem, `down` que caem e `flat` parados no preço, todos do mesmo dia. */
function moved(day: string, up: number, down: number, flat = 0): Follow[] {
  const changes = [...Array<number>(up).fill(0.01), ...Array<number>(down).fill(-0.02), ...Array<number>(flat).fill(0)];
  return changes.map((change, index) => follow(`PAPA${index}`, change, day));
}

/** Os papéis de preço antigo, pelo código. */
const stopped = (...symbols: string[]) => symbols.map((symbol) => follow(symbol, 0.03, "2026-12-16"));

/** Todo número da frase depois do primeiro, mais os papéis nomeados: tem de dar o total. */
function accounted(text: string): number {
  const [, ...rest] = text.split(/: |\. /);
  const counts = rest.join(" ").replaceAll(/\d{2}\/\d{2}/g, "").match(/\b\d+\b/g) ?? [];
  const named = rest.join(" ").match(/\b[A-Z]{4}\d{1,2}\b/g) ?? [];
  return counts.reduce((sum, count) => sum + Number(count), named.length);
}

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

  const nine = Array.from({ length: 9 }, (_, index) => `HOLD${index}`);
  it.each([
    ["pregão aberto", moved(TODAY, 7, 5), OPEN, "Você segue 12 ativos: 7 sobem e 5 caem hoje."],
    ["aberto, com parado", [...moved(TODAY, 7, 4), ...stopped("HOLD4")], OPEN, "Você segue 12 ativos: 7 sobem e 4 caem hoje. Sem preço de hoje: HOLD4."],
    ["aberto, com estável", moved(TODAY, 7, 4, 1), OPEN, "Você segue 12 ativos: 7 sobem, 4 caem e 1 está estável hoje."],
    ["depois do fechamento", moved(TODAY, 7, 5), CLOSED, "Você segue 12 ativos: 7 subiram e 5 caíram hoje."],
    ["pregão passado", moved(FRIDAY, 7, 5), SATURDAY, "Você segue 12 ativos: 7 subiram e 5 caíram no pregão de sexta, 18/12."],
    [
      "passado, com parado",
      [...moved(FRIDAY, 7, 4), ...stopped("HOLD4")],
      SATURDAY,
      "Você segue 12 ativos: 7 subiram e 4 caíram no pregão de sexta, 18/12. Sem preço de sexta, 18/12: HOLD4.",
    ],
    ["três parados", [...moved(TODAY, 1, 0), ...stopped("HOLD4", "BETA3", "AERF3")], OPEN, "Você segue 4 ativos: 1 sobe hoje. Sem preço de hoje: HOLD4, BETA3 e AERF3."],
    ["quatro parados ou mais", [...moved(TODAY, 2, 1), ...stopped(...nine)], OPEN, "Você segue 12 ativos: 2 sobem e 1 cai hoje. Sem preço de hoje: 9 ativos; a tabela diz o dia de cada um."],
    ["sem fechamento anterior", [...moved(TODAY, 1, 1), follow("NOVA3", null, TODAY)], OPEN, "Você segue 3 ativos: 1 sobe e 1 cai hoje. Sem fechamento anterior: NOVA3."],
    [
      "quatro sem fechamento anterior",
      [...moved(TODAY, 1, 0), ...["NOVA3", "NOVB3", "NOVC3", "NOVD3"].map((symbol) => follow(symbol, null, TODAY))],
      OPEN,
      "Você segue 5 ativos: 1 sobe hoje. Sem fechamento anterior: 4 ativos.",
    ],
    ["só um, que subiu", moved(TODAY, 1, 0), CLOSED, "Você segue 1 ativo: 1 subiu hoje."],
    ["só um, estável no passado", moved(FRIDAY, 0, 0, 1), SATURDAY, "Você segue 1 ativo: 1 ficou estável no pregão de sexta, 18/12."],
    ["nenhum se mede no dia", [follow("NOVA3", null, TODAY)], OPEN, "Você segue 1 ativo. Sem fechamento anterior: NOVA3."],
    ["relógio fora do ar", moved(FRIDAY, 7, 5), undefined, "Você segue 12 ativos: 7 subiram e 5 caíram no pregão de sexta, 18/12/2026."],
  ])("resume os seguidos, %s; a conta da frase fecha", (_case, follows, clock, text) => {
    expect(followsSummary(follows, clock)).toBe(text);
    if (clock !== undefined) expect(accounted(text)).toBe(follows.length);
  });

  it("não segue ninguém, ou nenhum dos seguidos tem preço", () => {
    expect(followsSummary([], OPEN)).toContain("ainda não segue");
    const unknown = ["XPTO3", "XPTO4"].map((symbol): Follow => ({ symbol, followed_at: "", asset: null }));
    expect(followsSummary(unknown, OPEN)).toBe("Você segue 2 ativos. Nenhum tem preço agora.");
  });

  it("o dia dos seguidos é o do preço mais novo; quem não tem preço dele fica à parte", () => {
    const follows = [follow("FORT3", 0.01, FRIDAY), ...stopped("HOLD4"), { symbol: "XPTO3", followed_at: "", asset: null }];
    const { day, dated, stale } = followsDay(follows);
    expect([day, dated.map(({ symbol }) => symbol), stale]).toEqual([FRIDAY, ["FORT3"], ["HOLD4", "XPTO3"]]);
    expect(followsDay([])).toEqual({ day: null, dated: [], stale: [] });
  });

  it("\"ao vivo\" só com o pregão aberto e o preço de hoje; o servidor manda `live` também para o de dias atrás", () => {
    const priced = (day: string) => follow("FORT3", 0.01, day).asset as MarketAsset;
    expect(priceLabel(priced(TODAY), OPEN)).toBe("ao vivo");
    expect(priceLabel(priced("2026-12-16"), OPEN)).toBe("fech. 16/12");
    expect(priceLabel(priced(TODAY), CLOSED)).toBe("fech. 23/12");
    expect(priceLabel(priced(FRIDAY), SATURDAY)).toBe("fech. 18/12");
    expect(priceLabel(priced(FRIDAY), undefined)).toBe("preço de 18/12");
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
