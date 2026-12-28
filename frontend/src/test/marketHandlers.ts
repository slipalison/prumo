import { http, HttpResponse } from "msw";
import type { ChangeCeiling } from "../api/assistantsTypes";
import type { SymbolSuggestion } from "../api/types";
import type { BenchmarkReturn, Criteria, Facet, Indicator, MarketAsset, MarketKind, MarketRow, ReturnPeriod, SavedScreen } from "../api/marketTypes";
import { assetCriteriaOf, rowCriteriaOf, seedOf } from "./basketFake";
import { wireCriteria } from "./basketWire";
import { progressOf } from "./answersFake";
import { movementBrief } from "./movementHandlers";
import { fakeBrief, fakeFacets, fakeSeal } from "./sealFake";

/*
 * O mercado falso (docs/api.md § Mercado): um universo pequeno de ações e FIIs
 * inventados, o rastreador com a mesma regra do servidor (faixas, "incluir
 * quem não tem o dado", listas, ordem com o sem-número no fim), a página do
 * ativo, os seguidos e os filtros guardados. Tickers e números são fictícios.
 */

export type MarketSeed = {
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

function row(seed: MarketSeed): MarketRow {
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
  const seeds: MarketSeed[] = [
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

/*
 * O retorno no período (docs/api.md § Mercado), com números inventados: a
 * janela de cada período, o retorno de cada papel (com os motivos de sem
 * número e as linhas que fogem da janela comum), os índices, o CDI e dois
 * ETFs da B3. A regra é a do servidor: `benchmark` ou `beat`, a folga sobre a
 * maior, o padrão da tabela que não recusa e as recusas com `benchmark` e
 * `gap` em campos próprios.
 */

type PeriodReturn = { price?: number; total?: number; gap?: string; totalGap?: string; base?: string; end?: string };
type SeedReturns = Partial<Record<ReturnPeriod, PeriodReturn>>;

const WINDOWS: Record<ReturnPeriod, { base_date: string; base_session: string; end_date: string }> = {
  ytd: { base_date: "2025-12-31", base_session: "2025-12-30", end_date: AS_OF },
  "12m": { base_date: "2025-11-27", base_session: "2025-11-27", end_date: AS_OF },
};

const LISTED_AFTER: SeedReturns = { ytd: { gap: "listed_after_base_date" }, "12m": { gap: "listed_after_base_date" } };

/** O retorno de cada papel do universo falso, nos dois períodos. */
const RETURNS: Record<string, SeedReturns> = {
  FORT3: { ytd: { price: 0.2245, total: 0.2261 }, "12m": { price: 0.301, total: 0.3402 } },
  ALFA4: { ytd: { price: 0.0841, total: 0.1712, base: "2025-12-23" }, "12m": { price: 0.1234, total: 0.2102 } },
  BETA3: { ytd: { price: -0.352, total: -0.349 }, "12m": { price: -0.4812, total: -0.479 } },
  DELT3: { ytd: { price: 0.161, total: 0.2258, end: "2026-11-20" }, "12m": { price: 0.1404, total: 0.221, end: "2026-11-20" } },
  GAMA11: { ytd: { price: 0.052, totalGap: "no_dividend_data" }, "12m": { price: 0.0733, totalGap: "no_dividend_data" } },
  HOLD4: { ytd: { price: 0.1902, total: 0.2441, base: "2025-12-17", end: "2026-11-25" }, "12m": { price: 0.2105, total: 0.2631 } },
  RECU3: { ytd: { gap: "unadjusted_corporate_event" }, "12m": { gap: "unadjusted_corporate_event" } },
  NOVA3: LISTED_AFTER,
  FAKE11: { ytd: { price: 0.0312, total: 0.1355 }, "12m": { price: 0.011, total: 0.1302 } },
  TIJO11: { ytd: { price: -0.052, total: 0.031 }, "12m": { price: -0.031, total: 0.095 } },
  PAPL11: { ytd: { price: -0.011, total: 0.129 }, "12m": { price: -0.022, total: 0.1405 } },
  HIBR11: { ytd: { price: 0.025, total: 0.1201 }, "12m": { price: 0.018, total: 0.129 } },
  FOFS11: { ytd: { price: 0.042, total: 0.133 }, "12m": { price: 0.021, total: 0.125 } },
  NOVO11: LISTED_AFTER,
};

/** Dois ETFs da B3 (fora do universo do Rastreador, mas valem como referência). */
const ETFS: Record<string, { label: string; returns: SeedReturns }> = {
  BOVA11: { label: "ISHARES BOVA", returns: { ytd: { price: 0.172, total: 0.181 }, "12m": { price: 0.205, total: 0.217 } } },
  IVVB11: { label: "ISHARES S&P 500", returns: { ytd: { price: 0.284, total: 0.284 }, "12m": { price: 0.351, total: 0.351 } } },
};

type IndexSeed = { label: string; kind: "index" | "rate"; returns: Record<ReturnPeriod, number>; asOf?: string };

const INDEXES: Record<string, IndexSeed> = {
  IBOV: { label: "Ibovespa", kind: "index", returns: { ytd: 0.184, "12m": 0.221 } },
  IBXX: { label: "IBrX 100", kind: "index", returns: { ytd: 0.179, "12m": 0.215 } },
  SMLL: { label: "Small Cap", kind: "index", returns: { ytd: 0.142, "12m": 0.168 } },
  IDIV: { label: "Índice Dividendos", kind: "index", returns: { ytd: 0.156, "12m": 0.19 }, asOf: "2026-11-26" },
  IFIX: { label: "IFIX", kind: "index", returns: { ytd: 0.081, "12m": 0.095 } },
  CDI: { label: "CDI", kind: "rate", returns: { ytd: 0.1302, "12m": 0.1435 } },
};

/** Os nomes de índice que o servidor aceita, dobrados como ele dobra (`ReferenceIndex::from_name`). */
const INDEX_NAMES = new Map([
  ["ibov", "IBOV"],
  ["ibovespa", "IBOV"],
  ["ifix", "IFIX"],
  ["smll", "SMLL"],
  ["small", "SMLL"],
  ["smallcap", "SMLL"],
  ["smallcaps", "SMLL"],
  ["idiv", "IDIV"],
  ["ibxx", "IBXX"],
  ["ibrx", "IBXX"],
  ["ibrx100", "IBXX"],
  ["cdi", "CDI"],
]);

const DEFAULT_BENCHMARK: Record<Criteria["universe"], string> = { stocks: "IBOV", funds: "IFIX" };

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
  /** O servidor de antes do Selo Prumo: sem `seal` nas linhas nem `seals` nas contagens. */
  noSeal: boolean;
  /** Índices sem número num período (`IBOV:12m`): o padrão degrada a coluna; o escolhido recusa. */
  indexesDown: Set<string>;
  /** O histórico de pregões em leitura: quase todo papel sem retorno (`history_pending`). */
  historyPending: boolean;
};

function fresh(): State {
  return {
    universe: sampleUniverse(),
    follows: new Map(),
    screens: [],
    held: new Set(["FAKE11"]),
    ceilings: new Map(),
    failing: false,
    noCriteria: false,
    noSeal: false,
    indexesDown: new Set(),
    historyPending: false,
  };
}

let state = fresh();
/** Os critérios que chegaram ao rastreador (o teste confere o que a tela mandou). */
export const screenRequests: Criteria[] = [];

export function resetMarket() {
  state = fresh();
  screenRequests.length = 0;
}

/** Tabela vazia: a primeira montagem ainda não terminou. */
/** Os filtros guardados (o que foi gravado; ou, com a lista, os que já existem). */
export function savedScreens(screens?: SavedScreen[]): SavedScreen[] {
  if (screens) state.screens = [...screens];
  return state.screens;
}

export function setMarketUniverse(rows: MarketRow[]) {
  state.universe = rows;
}

/** Acrescenta um papel ao universo (a demonstração tem casos que os testes do Rastreador não contam). */
export function addMarketPaper(seed: MarketSeed) {
  PREVIOUS[seed.symbol] = seed.previous;
  state.universe = [...state.universe, row(seed)];
}

export function marketWithoutCriteria(on: boolean) {
  state.noCriteria = on;
}

export function marketWithoutSeal(on: boolean) {
  state.noSeal = on;
}

export function failMarket(on: boolean) {
  state.failing = on;
}

/** Um índice (ou o CDI) sem número no período; sem período, nos dois. */
export function setIndexDown(code: string, on: boolean, period?: ReturnPeriod) {
  for (const one of period ? [period] : (["ytd", "12m"] as const)) {
    if (on) state.indexesDown.add(`${code}:${one}`);
    else state.indexesDown.delete(`${code}:${one}`);
  }
}

/** O histórico de pregões em leitura (as primeiras horas depois da atualização). */
export function setHistoryPending(on: boolean) {
  state.historyPending = on;
}

/** As sugestões da busca de ticker para os papéis do universo falso e os dois ETFs (a demonstração e os testes da referência). */
export function marketSuggestions(query: string): SymbolSuggestion[] {
  const upper = query.trim().toUpperCase();
  if (upper.length < 2) return [];
  const rows = state.universe
    .filter((r) => r.symbol.includes(upper) || r.name.includes(upper))
    .map((r): SymbolSuggestion => ({
      symbol: r.symbol,
      display_name: r.name,
      exchange: "SAO",
      suggested_class: r.kind === "fund" ? "br_reits" : "br_stocks",
      listed_on_b3: true,
      treasury: false,
    }));
  const etfs = Object.entries(ETFS)
    .filter(([symbol, etf]) => symbol.includes(upper) || etf.label.includes(upper))
    .map(([symbol, etf]): SymbolSuggestion => ({
      symbol,
      display_name: etf.label,
      exchange: "SAO",
      suggested_class: symbol === "IVVB11" ? "intl_stocks" : "br_stocks",
      listed_on_b3: true,
      treasury: false,
    }));
  return [...rows, ...etfs];
}

export function followSymbols(symbols: string[]) {
  for (const symbol of symbols) state.follows.set(symbol, "2026-11-30T12:00:00Z");
}

export function unfollowSymbols(symbols: string[]) {
  for (const symbol of symbols) state.follows.delete(symbol);
}

/** A resposta de `GET /market/follows`. */
export function followsView() {
  return {
    computed_at: "2026-11-27T23:00:00Z",
    follows: [...state.follows.entries()]
      .sort(([a], [b]) => a.localeCompare(b))
      .map(([symbol, followed_at]) => {
        const found = state.universe.find((r) => r.symbol === symbol);
        const assetClass = found?.kind === "fund" ? "br_reits" : "br_stocks";
        const questionnaire = found ? progressOf("b3", symbol, assetClass, state.held.has(symbol)) : null;
        return { symbol, followed_at, asset: found ? asset(found) : null, questionnaire };
      }),
  };
}

/** Os seguidos de agora. */
export function followedNow(): string[] {
  return [...state.follows.keys()];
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

/** Com faixa na Contra (mínimo ou máximo), o papel de referência sai do resultado e da contagem, como no servidor. */
function hidesBenchmark(criteria: Criteria, r: MarketRow): boolean {
  const range = criteria.ranges?.excess_return;
  return r.is_benchmark === true && range != null && (range.min != null || range.max != null);
}

function accepts(criteria: Criteria, r: MarketRow): boolean {
  if (!KINDS[criteria.universe].includes(r.kind)) return false;
  if (hidesBenchmark(criteria, r)) return false;
  if (!inRanges(criteria, r) || !inScale(criteria, r)) return false;
  if (!inList(criteria.sectors, r.sector) || !inList(criteria.segments, r.segment)) return false;
  if (!inList(criteria.seals, fakeSeal(r.symbol).level)) return false;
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
    ...movementBrief(r.symbol),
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

const problem = (status: number, code: string, detail: string, extensions: Record<string, string> = {}) =>
  HttpResponse.json({ code, title: detail, detail, status, ...extensions }, { status });

/** Uma recusa do pedido (o 422 do servidor), com o código e os campos de extensão. */
class Refusal extends Error {
  constructor(
    readonly code: string,
    readonly detail: string,
    readonly extensions: Record<string, string> = {},
  ) {
    super(detail);
  }
}

function periodReturn(symbol: string, period: ReturnPeriod): PeriodReturn | undefined {
  if (state.historyPending && symbol !== "FORT3") return { gap: "history_pending" };
  return (RETURNS[symbol] ?? ETFS[symbol]?.returns)?.[period];
}

/** O retorno total de um papel ou ETF como referência; sem ele, a recusa com o motivo. */
function assetBenchmark(code: string, period: ReturnPeriod): BenchmarkReturn {
  const row = state.universe.find((r) => r.symbol === code);
  const etf = ETFS[code];
  if (!row && !etf) throw new Refusal("benchmark_unknown", `${code} nao esta entre os papeis da B3 do Prumo.`, { benchmark: code });
  const own = periodReturn(code, period);
  if (own?.total === undefined) {
    const gap = own?.gap ?? own?.totalGap ?? "history_pending";
    throw new Refusal("benchmark_without_return", `${code} sem retorno total no periodo ${period}.`, { benchmark: code, gap });
  }
  const window = WINDOWS[period];
  return {
    code,
    label: row?.name ?? etf?.label ?? code,
    kind: "asset",
    total_return: own.total,
    base_date: window.base_date,
    end_date: window.end_date,
    value_as_of: own.end ?? window.end_date,
    gap: null,
  };
}

/** Uma referência do pedido; o índice sem número recusa só quando foi escolhido. */
function benchmarkOf(text: string, period: ReturnPeriod, explicit: boolean): BenchmarkReturn {
  const code = INDEX_NAMES.get(text.replaceAll(/[ ._-]/g, "").toLowerCase()) ?? text.trim().toUpperCase();
  const index = INDEXES[code];
  if (!index) return assetBenchmark(code, period);
  const window = WINDOWS[period];
  const down = state.indexesDown.has(`${code}:${period}`);
  if (down && explicit) throw new Refusal("benchmark_unavailable", `${code} ainda sem dado no periodo ${period}.`, { benchmark: code, gap: "history_pending" });
  return {
    code,
    label: index.label,
    kind: index.kind,
    total_return: down ? null : index.returns[period],
    base_date: window.base_date,
    end_date: window.end_date,
    value_as_of: down ? null : (index.asOf ?? window.end_date),
    gap: down ? "history_pending" : null,
  };
}

/** As referências do pedido: `benchmark` ou `beat` (nunca os dois), até 6 sem repetir; sem nada, a padrão. */
function benchmarksOf(criteria: Criteria, period: ReturnPeriod): BenchmarkReturn[] {
  if (criteria.benchmark && criteria.beat) throw new Refusal("validation_failed", "benchmark e beat juntos.");
  const explicit = criteria.beat ?? (criteria.benchmark ? [criteria.benchmark] : null);
  if (explicit && (explicit.length === 0 || explicit.length > 6)) throw new Refusal("validation_failed", "beat de 1 a 6.");
  const benchmarks = (explicit ?? [DEFAULT_BENCHMARK[criteria.universe]]).map((code) => benchmarkOf(code, period, explicit !== null));
  if (new Set(benchmarks.map((b) => b.code)).size !== benchmarks.length) throw new Refusal("validation_failed", "beat repetido.");
  return benchmarks;
}

/** A linha com o retorno do período: os três números ou os motivos, as datas efetivas e a marca de referência. */
function withReturns(r: MarketRow, period: ReturnPeriod, benchmarks: readonly BenchmarkReturn[]): MarketRow {
  const own = periodReturn(r.symbol, period) ?? { gap: "history_pending" };
  const totals = benchmarks.map((b) => b.total_return);
  const over = totals.includes(null) ? null : Math.max(...(totals as number[]));
  const values: MarketRow["values"] = { ...r.values };
  const gaps: MarketRow["gaps"] = { ...r.gaps };
  if (own.price === undefined) gaps.price_return = own.gap ?? "history_pending";
  else values.price_return = own.price;
  if (own.total === undefined) gaps.total_return = own.totalGap ?? own.gap ?? "history_pending";
  else values.total_return = own.total;
  if (own.total === undefined) gaps.excess_return = gaps.total_return;
  else if (over === null) gaps.excess_return = "benchmark_unavailable";
  else values.excess_return = Math.round((own.total - over) * 1e8) / 1e8;
  const window = WINDOWS[period];
  const dated = own.price !== undefined;
  return {
    ...r,
    values,
    gaps,
    return_dates: dated ? { base: own.base ?? window.base_session, end: own.end ?? window.end_date } : null,
    is_benchmark: benchmarks.some((b) => b.kind === "asset" && b.code === r.symbol),
  };
}

export const marketHandlers = [
  http.post("/api/v1/market/screen", async ({ request }) => {
    if (state.failing) return problem(500, "internal", "falha");
    const body = (await request.json()) as { criteria: Criteria; page?: number; page_size?: number };
    screenRequests.push(body.criteria);
    const universe = body.criteria.universe;
    // Não há ordem por selo (docs/selo.md): o nome não existe para o servidor.
    if (String(body.criteria.sort) === "seal") return problem(422, "validation_failed", "Valor desconhecido em sort: seal.");
    const period: ReturnPeriod = body.criteria.period ?? "12m";
    let benchmarks: BenchmarkReturn[];
    try {
      benchmarks = benchmarksOf(body.criteria, period);
    } catch (refusal) {
      if (!(refusal instanceof Refusal)) throw refusal;
      return problem(422, refusal.code, refusal.detail, refusal.extensions);
    }
    const kindRows = state.universe.filter((r) => KINDS[universe].includes(r.kind)).map((r) => withReturns(r, period, benchmarks));
    const passing = sorted(kindRows.filter((r) => accepts(body.criteria, r)), body.criteria);
    const page = body.page ?? 1;
    const size = body.page_size ?? 500;
    const built = state.universe.length > 0;
    return HttpResponse.json({
      as_of: state.universe.length > 0 ? AS_OF : null,
      computed_at: state.universe.length > 0 ? "2026-11-27T23:00:00Z" : null,
      total: passing.length,
      page,
      page_size: size,
      rows: passing.slice((page - 1) * size, page * size).map((r) => (state.noSeal ? onWire(r) : { ...onWire(r), seal: fakeBrief(r.symbol) })),
      facets: {
        sectors: facets(universe, "sector"),
        segments: facets(universe, "segment"),
        universe: kindRows.length,
        returns_pending: kindRows.filter((r) => r.gaps.price_return === "history_pending").length,
        ...(state.noSeal ? {} : { seals: fakeFacets(kindRows.map((r) => r.symbol)) }),
      },
      period: built ? { code: period, ...WINDOWS[period] } : null,
      benchmarks,
    });
  }),
  http.get("/api/v1/market/assets/:symbol", ({ params }) => {
    const found = state.universe.find((r) => r.symbol === String(params.symbol).toUpperCase());
    return found ? HttpResponse.json(asset(found)) : problem(404, "not_found", "nao encontrado");
  }),
  http.get("/api/v1/market/follows", () => HttpResponse.json(followsView())),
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
