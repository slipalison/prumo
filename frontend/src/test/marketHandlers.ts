import { http, HttpResponse } from "msw";
import type { ChangeCeiling } from "../api/assistantsTypes";
import type { Criteria, Facet, Indicator, MarketAsset, MarketKind, MarketRow, SavedScreen } from "../api/marketTypes";
import { assetCriteriaOf, rowCriteriaOf, seedOf } from "./basketFake";
import { wireCriteria } from "./basketWire";
import { progressOf } from "./answersFake";

/*
 * O mercado falso (docs/api.md § Mercado): um universo pequeno de ações e FIIs
 * inventados, o rastreador com a mesma regra do servidor (faixas, "incluir
 * quem não tem o dado", listas, ordem com o sem-número no fim), a página do
 * ativo, os seguidos e os filtros guardados. Tickers e números são fictícios.
 */

type Seed = {
  symbol: string;
  kind: MarketKind;
  name: string;
  sector: string | null;
  segment: string | null;
  price: number;
  previous: number | null;
  liquidity: number;
  values?: Partial<Record<Indicator, number>>;
  gaps?: Partial<Record<Indicator, string>>;
  recovery?: boolean;
};

function row(seed: Seed): MarketRow {
  return {
    symbol: seed.symbol,
    kind: seed.kind,
    name: seed.name,
    issuer: seed.symbol.slice(0, 4),
    sector: seed.sector,
    subsector: null,
    segment: seed.segment,
    price: seed.price,
    price_date: "2026-11-27",
    liquidity: seed.liquidity,
    sessions: 30,
    values: { price: seed.price, liquidity: seed.liquidity, ...seed.values },
    gaps: seed.gaps ?? {},
    judicial_recovery: seed.recovery ?? (seed.kind === "fund" ? null : false),
    followed: false,
    in_portfolio: false,
  };
}

const PREVIOUS: Record<string, number | null> = {};

/** O universo fictício: 8 ações (uma unit, um banco, uma em recuperação judicial) e 6 FIIs. */
export function sampleUniverse(): MarketRow[] {
  const seeds: Seed[] = [
    {
      symbol: "FORT3",
      kind: "stock",
      name: "FORTE INDÚSTRIA",
      sector: "Bens Industriais",
      segment: "Motores, Compressores e Outros",
      price: 42,
      previous: 40,
      liquidity: 185_000_000,
      values: { price_to_earnings: 23.3, price_to_book: 4.2, dividend_yield: 0.05, roe: 0.18, net_margin: 0.1, ebitda_margin: 0.22, net_debt_to_ebitda: 0.4, net_debt_to_equity: 0.1, revenue_cagr: 0.12, earnings_cagr: 0.15, market_cap: 176_000_000_000 },
    },
    {
      symbol: "ALFA4",
      kind: "stock",
      name: "ALFA ENERGIA",
      sector: "Utilidade Pública",
      segment: "Energia Elétrica",
      price: 11.5,
      previous: 11.62,
      liquidity: 64_000_000,
      values: { price_to_earnings: 6.1, price_to_book: 1.1, dividend_yield: 0.092, roe: 0.17, net_margin: 0.21, ebitda_margin: 0.48, net_debt_to_ebitda: 2.8, net_debt_to_equity: 1.3, revenue_cagr: 0.06, earnings_cagr: 0.04, market_cap: 23_000_000_000 },
    },
    {
      symbol: "BETA3",
      kind: "stock",
      name: "BETA VAREJO",
      sector: "Consumo Cíclico",
      segment: "Tecidos, Vestuário e Calçados",
      price: 7.8,
      previous: 7.5,
      liquidity: 21_000_000,
      values: { price_to_book: 0.9, dividend_yield: 0.012, net_debt_to_equity: 0.7, revenue_cagr: -0.02, market_cap: 3_100_000_000 },
      gaps: { price_to_earnings: "non_positive_base", roe: "non_positive_base", net_margin: "non_positive_base", ebitda_margin: "not_reported", net_debt_to_ebitda: "non_positive_base", earnings_cagr: "non_positive_endpoint" },
    },
    {
      symbol: "DELT3",
      kind: "stock",
      name: "DELTA BANCO",
      sector: "Financeiro",
      segment: "Bancos",
      price: 30.2,
      previous: 30.2,
      liquidity: 410_000_000,
      values: { price_to_earnings: 7.9, price_to_book: 1.4, dividend_yield: 0.078, roe: 0.19, earnings_cagr: 0.09, market_cap: 290_000_000_000 },
      gaps: { net_margin: "financial_template", ebitda_margin: "financial_template", net_debt_to_ebitda: "financial_template", net_debt_to_equity: "financial_template", revenue_cagr: "financial_template" },
    },
    {
      symbol: "GAMA11",
      kind: "unit",
      name: "GAMA TRANSMISSÃO",
      sector: "Utilidade Pública",
      segment: "Energia Elétrica",
      price: 36.4,
      previous: 36.1,
      liquidity: 88_000_000,
      values: { dividend_yield: 0.101, roe: 0.21, net_margin: 0.33, ebitda_margin: 0.7, net_debt_to_ebitda: 3.1, net_debt_to_equity: 0.9, revenue_cagr: 0.08, earnings_cagr: 0.07 },
      gaps: { price_to_earnings: "unit", price_to_book: "unit", market_cap: "unit" },
    },
    {
      symbol: "HOLD4",
      kind: "stock",
      name: "HOLD PARTICIPAÇÕES",
      sector: "Financeiro",
      segment: "Holdings Diversificadas",
      price: 9.9,
      previous: 9.8,
      liquidity: 150_000_000,
      values: { price_to_earnings: 7.2, price_to_book: 1.3, dividend_yield: 0.071, roe: 0.18, net_debt_to_equity: 0.05, earnings_cagr: 0.11, market_cap: 98_000_000_000 },
      gaps: { net_margin: "holding", ebitda_margin: "holding", net_debt_to_ebitda: "holding", revenue_cagr: "holding" },
    },
    {
      symbol: "RECU3",
      kind: "stock",
      name: "RECUPERA SA",
      sector: "Consumo Cíclico",
      segment: "Construção Civil",
      price: 0.84,
      previous: 0.9,
      liquidity: 900_000,
      values: { dividend_yield: 0, market_cap: 180_000_000 },
      gaps: { price_to_earnings: "non_positive_base", price_to_book: "non_positive_base", roe: "non_positive_base", net_margin: "non_positive_base", ebitda_margin: "non_positive_base", net_debt_to_ebitda: "non_positive_base", net_debt_to_equity: "non_positive_base", revenue_cagr: "insufficient_history", earnings_cagr: "non_positive_endpoint" },
      recovery: true,
    },
    {
      symbol: "NOVA3",
      kind: "stock",
      name: "NOVA TECNOLOGIA",
      sector: "Tecnologia da Informação",
      segment: "Programas e Serviços",
      price: 18.3,
      previous: null,
      liquidity: 2_400_000,
      gaps: { price_to_earnings: "pending", price_to_book: "pending", dividend_yield: "no_dividend_data", roe: "pending", net_margin: "pending", ebitda_margin: "pending", net_debt_to_ebitda: "pending", net_debt_to_equity: "pending", revenue_cagr: "pending", earnings_cagr: "pending", market_cap: "no_shares" },
    },
    {
      symbol: "FAKE11",
      kind: "fund",
      name: "FII FAKE LOGÍSTICA",
      sector: "Tijolo",
      segment: "Logística",
      price: 95,
      previous: 96.2,
      liquidity: 12_000_000,
      values: { price_to_book: 0.95, dividend_yield: 0.1263, vacancy: 0.05, net_assets: 2_400_000_000 },
    },
    {
      symbol: "TIJO11",
      kind: "fund",
      name: "FII TIJOLO LAJES",
      sector: "Tijolo",
      segment: "Lajes Corporativas",
      price: 61.5,
      previous: 61.1,
      liquidity: 3_100_000,
      values: { price_to_book: 0.72, dividend_yield: 0.098, vacancy: 0.21, net_assets: 900_000_000 },
    },
    {
      symbol: "PAPL11",
      kind: "fund",
      name: "FII PAPEL RECEBÍVEIS",
      sector: "Papel",
      segment: "Títulos e Valores Mobiliários",
      price: 9.6,
      previous: 9.58,
      liquidity: 18_500_000,
      values: { price_to_book: 1.02, dividend_yield: 0.141, net_assets: 3_800_000_000 },
      gaps: { vacancy: "no_rental_property" },
    },
    {
      symbol: "HIBR11",
      kind: "fund",
      name: "FII HÍBRIDO RENDA",
      sector: "Híbrido",
      segment: "Multicategoria",
      price: 101.2,
      previous: 100.9,
      liquidity: 5_600_000,
      values: { price_to_book: 0.98, dividend_yield: 0.112, vacancy: 0.08, net_assets: 1_500_000_000 },
    },
    {
      symbol: "FOFS11",
      kind: "fund",
      name: "FII FUNDO DE FUNDOS",
      sector: "Fundo de fundos",
      segment: "Multicategoria",
      price: 82.4,
      previous: 83,
      liquidity: 2_100_000,
      values: { price_to_book: 0.88, dividend_yield: 0.118, net_assets: 700_000_000 },
      gaps: { vacancy: "no_rental_property" },
    },
    {
      symbol: "NOVO11",
      kind: "fund",
      name: "FII NOVO",
      sector: null,
      segment: null,
      price: 10.1,
      previous: null,
      liquidity: 150_000,
      values: { dividend_yield: 0 },
      gaps: { price_to_book: "pending", vacancy: "pending", net_assets: "pending" },
    },
  ];
  for (const seed of seeds) PREVIOUS[seed.symbol] = seed.previous;
  return seeds.map(row);
}

const AS_OF = "2026-11-27";

type State = {
  universe: MarketRow[];
  follows: Map<string, string>;
  screens: SavedScreen[];
  held: Set<string>;
  /** O teto escolhido de um papel da carteira falsa (`null` = sem teto); sem entrada, o de exemplo. */
  ceilings: Map<string, ChangeCeiling | null>;
  failing: boolean;
  /** O servidor de antes da coluna Seus critérios: as linhas vêm sem `criteria`. */
  noCriteria: boolean;
};

function fresh(): State {
  return { universe: sampleUniverse(), follows: new Map(), screens: [], held: new Set(["FAKE11"]), ceilings: new Map(), failing: false, noCriteria: false };
}

let state = fresh();
/** Os critérios que chegaram ao rastreador (o teste confere o que a tela mandou). */
export const screenRequests: Criteria[] = [];

export function resetMarket() {
  state = fresh();
  screenRequests.length = 0;
}

/** Tabela vazia: a primeira montagem ainda não terminou. */
export function setMarketUniverse(rows: MarketRow[]) {
  state.universe = rows;
}

export function marketWithoutCriteria(on: boolean) {
  state.noCriteria = on;
}

export function failMarket(on: boolean) {
  state.failing = on;
}

export function followSymbols(symbols: string[]) {
  for (const symbol of symbols) state.follows.set(symbol, "2026-11-30T12:00:00Z");
}

export function unfollowSymbols(symbols: string[]) {
  for (const symbol of symbols) state.follows.delete(symbol);
}

/** Papéis na carteira falsa (o `held` da página do ativo e das referências). */
export function holdSymbols(symbols: string[]) {
  for (const symbol of symbols) state.held.add(symbol);
}

/** Tira o papel da carteira falsa (o Desfazer de uma entrada feita pelo assistente). */
export function releaseSymbol(symbol: string) {
  state.held.delete(symbol);
  state.ceilings.delete(symbol);
}

/** O teto de um papel da carteira falsa; `null` tira o teto. */
export function setFakeCeiling(symbol: string, ceiling: ChangeCeiling | null) {
  state.ceilings.set(symbol, ceiling);
}

/** O teto escolhido; `undefined` quando o teste não mexeu (vale o de exemplo). */
export function fakeCeilingOf(symbol: string): ChangeCeiling | null | undefined {
  return state.ceilings.get(symbol);
}

/** O que o mercado falso sabe de um papel: se está no universo (e de que tipo), seguido e na carteira. */
export function marketSymbolState(symbol: string): { kind: MarketKind | null; followed: boolean; held: boolean } {
  const found = state.universe.find((r) => r.symbol === symbol);
  return { kind: found?.kind ?? null, followed: state.follows.has(symbol), held: state.held.has(symbol) };
}

/** A linha do universo falso (para o cadastro e as referências da página); `undefined` fora dele. */
export function marketRowOf(symbol: string): MarketRow | undefined {
  return state.universe.find((r) => r.symbol === symbol.toUpperCase());
}

/** Se o papel está na carteira falsa, e com que id (o mesmo de `GET /market/assets/{symbol}`). */
export function heldAssetId(symbol: string): string | null {
  return state.held.has(symbol.toUpperCase()) ? `a-${symbol.toLowerCase()}` : null;
}

const KINDS: Record<Criteria["universe"], MarketKind[]> = { stocks: ["stock", "unit"], funds: ["fund"] };

/**
 * A régua da pessoa na linha (Seus critérios), pela semente da cesta falsa
 * (test/basketFake.ts); o papel da carteira traz a nota completa. Sem
 * semente, sem régua (`null`). Com `noCriteria`, o servidor de antes da coluna.
 */
function criteriaOf(r: MarketRow): MarketRow["criteria"] {
  const seed = seedOf(r.symbol);
  if (!seed) return null;
  const held = state.held.has(r.symbol);
  return { ...rowCriteriaOf(seed), in_portfolio: held, full_score: held ? (seed.inPortfolio?.full_score ?? 7) : null };
}

/** A linha como o servidor a manda: a régua na forma do contrato da H-back (`CriteriaDto`). */
function onWire(r: MarketRow) {
  const row = marked(r);
  if (!("criteria" in row)) return row;
  const seed = seedOf(r.symbol);
  const own = row.criteria;
  if (!seed || !own) return { ...row, criteria: null };
  const sheet = assetCriteriaOf(seed);
  return {
    ...row,
    criteria: wireCriteria({ ...sheet, scale: seed.scale, in_portfolio: own.in_portfolio, full_score: own.full_score, full_score_range: own.in_portfolio ? null : sheet.full_score_range }),
  };
}

function marked(r: MarketRow): MarketRow {
  const base = { ...r, followed: state.follows.has(r.symbol), in_portfolio: state.held.has(r.symbol) };
  return state.noCriteria ? base : { ...base, criteria: criteriaOf(r) };
}

/** Passa nas faixas? Sem o dado, só se a pessoa marcou "incluir quem não tem o dado" para o indicador. */
function inRanges(criteria: Criteria, r: MarketRow): boolean {
  for (const [key, range] of Object.entries(criteria.ranges ?? {})) {
    if (!range || ((range.min ?? null) === null && (range.max ?? null) === null)) continue;
    const indicator = key as Indicator;
    const value = r.values[indicator];
    if (value === undefined) {
      if (!(criteria.include_missing ?? []).includes(indicator)) return false;
      continue;
    }
    if (value < (range.min ?? Number.NEGATIVE_INFINITY) || value > (range.max ?? Number.POSITIVE_INFINITY)) return false;
  }
  return true;
}

/** Sem lista escolhida, tudo passa; com lista, só o valor que está nela. */
function inList(chosen: readonly string[] | undefined, value: string | null): boolean {
  return !chosen || chosen.length === 0 || chosen.includes(value ?? "");
}

/** Seus critérios: aderência e cobertura mínimas; sem régua (ou sem cobertura suficiente) não passa. */
function inScale(criteria: Criteria, r: MarketRow): boolean {
  const min = criteria.adherence_min ?? null;
  const coverage = criteria.coverage_min ?? null;
  if (min === null && coverage === null) return true;
  const own = criteriaOf(r);
  if (!own || own.adherence_percent === null) return false;
  if (min !== null && (!own.sufficient || own.adherence_percent < min)) return false;
  return coverage === null || own.coverage_percent >= coverage;
}

function accepts(criteria: Criteria, r: MarketRow): boolean {
  if (!KINDS[criteria.universe].includes(r.kind)) return false;
  if (!inRanges(criteria, r) || !inScale(criteria, r)) return false;
  if (!inList(criteria.sectors, r.sector) || !inList(criteria.segments, r.segment)) return false;
  return !(criteria.exclude_judicial_recovery && r.judicial_recovery === true);
}

function sortValue(r: MarketRow, key: string): string | number | undefined {
  if (key === "symbol" || key === "name") return r[key];
  if (key === "sector" || key === "segment") return r[key] ?? undefined;
  // Seus critérios: a aderência de quem tem cobertura; sem dado vai para o fim.
  if (key === "criteria") {
    const own = criteriaOf(r);
    return own?.sufficient ? (own.adherence_percent ?? undefined) : undefined;
  }
  return r.values[key as Indicator];
}

function sorted(rows: MarketRow[], criteria: Criteria): MarketRow[] {
  const key = criteria.sort ?? "symbol";
  const sign = criteria.direction === "desc" ? -1 : 1;
  return [...rows].sort((a, b) => {
    const va = sortValue(a, key);
    const vb = sortValue(b, key);
    if (va === undefined && vb === undefined) return a.symbol.localeCompare(b.symbol);
    if (va === undefined) return 1;
    if (vb === undefined) return -1;
    const order = typeof va === "number" && typeof vb === "number" ? va - vb : String(va).localeCompare(String(vb), "pt-BR");
    return order === 0 ? a.symbol.localeCompare(b.symbol) : sign * order;
  });
}

function facets(universe: Criteria["universe"], column: "sector" | "segment"): Facet[] {
  const counts = new Map<string, number>();
  for (const r of state.universe) {
    const value = r[column];
    if (KINDS[universe].includes(r.kind) && value) counts.set(value, (counts.get(value) ?? 0) + 1);
  }
  return [...counts.entries()].sort(([a], [b]) => a.localeCompare(b, "pt-BR")).map(([name, count]) => ({ name, count }));
}

function asset(r: MarketRow): MarketAsset {
  const previous = PREVIOUS[r.symbol] ?? null;
  return {
    ...marked(r),
    isin: `BR${r.issuer}ACNOR0`,
    asset_id: state.held.has(r.symbol) ? `a-${r.symbol.toLowerCase()}` : null,
    computed_at: "2026-11-27T23:00:00Z",
    now: {
      price: r.price,
      source: "close",
      as_of: "2026-11-27T20:00:00Z",
      previous_close: previous,
      previous_date: previous === null ? null : "2026-11-26",
      day_change: previous === null ? null : Math.round((r.price / previous - 1) * 1e6) / 1e6,
    },
  };
}

const problem = (status: number, code: string, detail: string) => HttpResponse.json({ code, title: detail, detail, status }, { status });

export const marketHandlers = [
  http.post("/api/v1/market/screen", async ({ request }) => {
    if (state.failing) return problem(500, "internal", "falha");
    const body = (await request.json()) as { criteria: Criteria; page?: number; page_size?: number };
    screenRequests.push(body.criteria);
    const universe = body.criteria.universe;
    const passing = sorted(state.universe.filter((r) => accepts(body.criteria, r)), body.criteria);
    const page = body.page ?? 1;
    const size = body.page_size ?? 500;
    return HttpResponse.json({
      as_of: state.universe.length > 0 ? AS_OF : null,
      computed_at: state.universe.length > 0 ? "2026-11-27T23:00:00Z" : null,
      total: passing.length,
      page,
      page_size: size,
      rows: passing.slice((page - 1) * size, page * size).map(onWire),
      facets: {
        sectors: facets(universe, "sector"),
        segments: facets(universe, "segment"),
        universe: state.universe.filter((r) => KINDS[universe].includes(r.kind)).length,
      },
    });
  }),
  http.get("/api/v1/market/assets/:symbol", ({ params }) => {
    const found = state.universe.find((r) => r.symbol === String(params.symbol).toUpperCase());
    return found ? HttpResponse.json(asset(found)) : problem(404, "not_found", "nao encontrado");
  }),
  http.get("/api/v1/market/follows", () =>
    HttpResponse.json({
      computed_at: "2026-11-27T23:00:00Z",
      follows: [...state.follows.entries()]
        .sort(([a], [b]) => a.localeCompare(b))
        .map(([symbol, followed_at]) => {
          const found = state.universe.find((r) => r.symbol === symbol);
          const assetClass = found?.kind === "fund" ? "br_reits" : "br_stocks";
          const questionnaire = found ? progressOf("b3", symbol, assetClass, state.held.has(symbol)) : null;
          return { symbol, followed_at, asset: found ? asset(found) : null, questionnaire };
        }),
    }),
  ),
  http.put("/api/v1/market/follows/:symbol", ({ params }) => {
    const upper = String(params.symbol).toUpperCase();
    if (!state.universe.some((r) => r.symbol === upper)) return problem(422, "validation_failed", "Simbolo fora do universo de acoes e FIIs da B3.");
    if (!state.follows.has(upper)) state.follows.set(upper, "2026-11-30T12:00:00Z");
    return new HttpResponse(null, { status: 204 });
  }),
  http.delete("/api/v1/market/follows/:symbol", ({ params }) => {
    const upper = String(params.symbol).toUpperCase();
    if (!state.follows.delete(upper)) return problem(404, "not_found", "nao encontrado");
    return new HttpResponse(null, { status: 204 });
  }),
  http.get("/api/v1/market/screens", () => HttpResponse.json({ screens: state.screens })),
  http.post("/api/v1/market/screens", async ({ request }) => {
    const body = (await request.json()) as { name: string; criteria: Criteria };
    const name = body.name.trim();
    if (state.screens.some((s) => s.name === name)) return problem(409, "screen_name_taken", "Ja existe um filtro com esse nome");
    const saved: SavedScreen = { id: `s-${state.screens.length + 1}`, name, criteria: body.criteria, created_at: "2026-11-30T12:00:00Z" };
    state.screens.push(saved);
    return HttpResponse.json(saved, { status: 201 });
  }),
  http.delete("/api/v1/market/screens/:id", ({ params }) => {
    const before = state.screens.length;
    state.screens = state.screens.filter((s) => s.id !== params.id);
    return state.screens.length === before ? problem(404, "not_found", "nao encontrado") : new HttpResponse(null, { status: 204 });
  }),
];
