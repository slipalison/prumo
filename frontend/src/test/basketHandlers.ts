import { http, HttpResponse, type HttpHandler } from "msw";
import { OPEN_FILTER, type BasketSettings, type RulerFilter, type RulerSort } from "../api/basketTypes";
import type { WireAssetCriteria } from "../api/basketWire";
import { ASSET_CLASSES, type AssetClass } from "../api/types";
import { assetCriteriaOf, CANDIDATE_SEEDS, candidatesPage, DEFAULT_SETTINGS, RULER_SORT_KEYS, seedOf, type CandidateSeed, type RulerQuery } from "./basketFake";
import { wireAssetCriteria, wireCandidatesPage } from "./basketWire";

/*
 * As rotas da cesta no banco falso: a régua de cada classe
 * (`/strategies/candidates`), os ajustes da cesta (`/settings/strategy`) e a
 * folha "De onde vem" (`/market/assets/{s}/criteria`, `/market/us/{s}/criteria`).
 * Os estados de borda trocam as sementes de uma classe. FICTÍCIO.
 */

type BasketState = {
  seeds: Record<AssetClass, CandidateSeed[]>;
  settings: BasketSettings;
  failing: boolean;
  /** Objetivos de renda (o `stopped` e o histórico curto só excluem neles). */
  incomeObjectives: Set<string>;
  /** Os ajustes que chegaram (o teste confere o que a tela mandou). */
  saved: BasketSettings[];
  /** As consultas da régua que chegaram (`?class=…&answers=…`), para o teste conferir filtros e página. */
  queries: string[];
};

function freshSeeds(): Record<AssetClass, CandidateSeed[]> {
  return Object.fromEntries(ASSET_CLASSES.map((c) => [c, [...CANDIDATE_SEEDS[c]]])) as Record<AssetClass, CandidateSeed[]>;
}

function fresh(): BasketState {
  return { seeds: freshSeeds(), settings: { ...DEFAULT_SETTINGS }, failing: false, incomeObjectives: new Set(["g-1"]), saved: [], queries: [] };
}

let state = fresh();

export function resetBasket(): void {
  state = fresh();
}

/** Troca as sementes de uma classe (vazia, só da carteira, sem os dos EUA…). */
export function setBasketSeeds(assetClass: AssetClass, seeds: CandidateSeed[]): void {
  state.seeds[assetClass] = seeds;
}

export function basketSeeds(assetClass: AssetClass): CandidateSeed[] {
  return state.seeds[assetClass];
}

export function basketSettings(): BasketSettings {
  return state.settings;
}

export function failBasket(on: boolean): void {
  state.failing = on;
}

export function savedBasketSettings(): BasketSettings[] {
  return state.saved;
}

/** As consultas da régua que chegaram, na ordem. */
export function rulerQueries(): string[] {
  return state.queries;
}

/** O estado de borda "só ativos da carteira": cada classe fica só com quem já está nela. */
export function onlyPortfolioSeeds(): void {
  for (const c of ASSET_CLASSES) state.seeds[c] = state.seeds[c].filter((s) => s.inPortfolio);
}

/** A lista de estudo dos EUA vazia: saem os papéis dos EUA (os ETFs da B3 ficam). */
export function emptyStudyList(): void {
  for (const c of ASSET_CLASSES) state.seeds[c] = state.seeds[c].filter((s) => !s.origin.startsWith("us_"));
}

/** Papel sem semente: a resposta de quem não tem pergunta ligada (sem régua, fora da carteira). */
function unlinked(symbol: string, market: "b3" | "us"): WireAssetCriteria {
  return {
    symbol: symbol.toUpperCase(),
    market,
    asset_class: market === "us" ? "intl_stocks" : "br_stocks",
    in_portfolio: false,
    asset_id: null,
    needs_study: true,
    criteria: null,
    questions: [],
    manual_questions: 20,
  };
}

/** A regra "só para ver" da consulta (os três números juntos), `null` sem ela, ou o erro (como o servidor). */
function draftOf(url: URL): BasketSettings | null | string {
  const values = ["basket_size", "min_liquidity", "max_per_segment"].map((name) => url.searchParams.get(name));
  const given = values.filter((v) => v !== null).length;
  if (given === 0) return null;
  if (given < values.length) return "a regra so para ver vai com os tres numeros";
  const [size, liquidity, segment] = values.map(Number);
  return { basket_size: size ?? Number.NaN, min_liquidity: liquidity ?? Number.NaN, max_per_segment: segment ?? Number.NaN };
}

/** Os valores que cada filtro aceita (o servidor recusa o resto com 422). */
const FILTER_VALUES: Record<"answers" | "payer" | "holding" | "status", readonly string[]> = {
  answers: ["all", "without_no"],
  payer: ["all", "paying"],
  holding: ["all", "in", "out"],
  status: ["all", "members", "excluded"],
};

/** Os parâmetros que a rota conhece; qualquer outro (o `order` de antes, por exemplo) é recusado, como no servidor. */
const KNOWN_PARAMS = new Set([
  "class",
  "objective_id",
  "page",
  "page_size",
  "basket_size",
  "min_liquidity",
  "max_per_segment",
  "reason",
  "q",
  "sort",
  "direction",
  ...Object.keys(FILTER_VALUES),
]);

/** A ordem pedida (`sort` e `direction`), `null` sem ela, ou o erro com o texto do servidor. */
function sortOf(url: URL): RulerSort | null | string {
  const sort = url.searchParams.get("sort");
  const direction = url.searchParams.get("direction");
  if (sort === null) return direction === null ? null : "direction vai junto com sort.";
  const first = RULER_SORT_KEYS[sort];
  if (!first) return `Valor desconhecido em sort: ${sort}.`;
  if (direction !== null && direction !== "asc" && direction !== "desc") return `Valor desconhecido em direction: ${direction}.`;
  return { sort, direction: direction ?? first };
}

/** Os filtros, a ordem e a página da consulta, ou o erro (como o servidor). Sem `page_size`, o padrão do servidor (1000). */
function rulerQueryOf(url: URL): RulerQuery | string {
  const unknown = [...url.searchParams.keys()].find((key) => !KNOWN_PARAMS.has(key));
  if (unknown) return `Parametro desconhecido: ${unknown}.`;
  const sort = sortOf(url);
  if (typeof sort === "string") return sort;
  const filter: RulerFilter = { ...OPEN_FILTER };
  for (const [key, allowed] of Object.entries(FILTER_VALUES) as Array<[keyof typeof FILTER_VALUES, readonly string[]]>) {
    const value = url.searchParams.get(key);
    if (value === null) continue;
    if (!allowed.includes(value)) return `${key} invalido`;
    Object.assign(filter, { [key]: value });
  }
  filter.reason = url.searchParams.get("reason");
  filter.q = url.searchParams.get("q") ?? "";
  const page = Number(url.searchParams.get("page") ?? "1");
  const pageSize = Number(url.searchParams.get("page_size") ?? "1000");
  if (!Number.isInteger(page) || page < 1 || !Number.isInteger(pageSize) || pageSize < 1) return "pagina invalida";
  return { filter, page, pageSize, sort };
}

const problem = (status: number, code: string, detail: string) => HttpResponse.json({ code, title: detail, detail, status }, { status });

function settingsProblem(body: BasketSettings): string | null {
  if (!Number.isInteger(body.basket_size) || body.basket_size < 3 || body.basket_size > 10) return "basket_size fora de 3 a 10";
  if (!Number.isInteger(body.max_per_segment) || body.max_per_segment < 1 || body.max_per_segment > 10) return "max_per_segment fora de 1 a 10";
  if (!(body.min_liquidity >= 0)) return "min_liquidity negativo";
  return null;
}

export const basketHandlers: HttpHandler[] = [
  http.get("/api/v1/strategies/candidates", ({ request }) => {
    if (state.failing) return problem(500, "internal", "falha");
    const url = new URL(request.url);
    const assetClass = url.searchParams.get("class") as AssetClass | null;
    if (!assetClass || !ASSET_CLASSES.includes(assetClass)) return problem(422, "strategy_class_required", "classe obrigatoria");
    const objectiveId = url.searchParams.get("objective_id");
    const income = objectiveId !== null && state.incomeObjectives.has(objectiveId);
    const draft = draftOf(url);
    if (typeof draft === "string") return problem(422, "validation_failed", draft);
    const wrong = draft && settingsProblem(draft);
    if (wrong) return problem(422, "validation_failed", wrong);
    const query = rulerQueryOf(url);
    if (typeof query === "string") return problem(422, "validation_failed", query);
    state.queries.push(url.search);
    const page = candidatesPage(assetClass, state.seeds[assetClass], draft ?? state.settings, objectiveId, income, query);
    return HttpResponse.json(wireCandidatesPage(page, income, draft !== null));
  }),
  http.get("/api/v1/settings/strategy", () => HttpResponse.json(state.settings)),
  http.put("/api/v1/settings/strategy", async ({ request }) => {
    const body = (await request.json()) as BasketSettings;
    const wrong = settingsProblem(body);
    if (wrong) return problem(422, "validation_failed", wrong);
    state.saved.push(body);
    state.settings = { ...body };
    return HttpResponse.json(state.settings);
  }),
  http.get("/api/v1/market/assets/:symbol/criteria", ({ params }) => {
    if (state.failing) return problem(500, "internal", "falha");
    const seed = seedOf(String(params.symbol));
    if (seed?.origin.startsWith("us_")) return problem(404, "not_found", "nao encontrado");
    return HttpResponse.json(seed ? wireAssetCriteria(assetCriteriaOf(seed), seed.asset_class) : unlinked(String(params.symbol), "b3"));
  }),
  http.get("/api/v1/market/us/:symbol/criteria", ({ params }) => {
    if (state.failing) return problem(500, "internal", "falha");
    const seed = seedOf(String(params.symbol));
    if (seed && !seed.origin.startsWith("us_")) return problem(404, "not_found", "nao encontrado");
    return HttpResponse.json(seed ? wireAssetCriteria(assetCriteriaOf(seed), seed.asset_class) : unlinked(String(params.symbol), "us"));
  }),
];
