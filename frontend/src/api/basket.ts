import { keepPreviousData, useMutation, useQueries, useQuery, useQueryClient } from "@tanstack/react-query";
import { useDebouncedValue } from "../lib/useDebouncedValue";
import { request } from "./client";
import { scoped } from "./scope";
import { strategyKeys } from "./strategy";
import { assetCriteriaOf, candidatesPageOf } from "./basketAdapter";
import { OPEN_FILTER, type AssetCriteria, type BasketSettings, type CandidatesPage, type CriteriaMarket, type RulerFilter } from "./basketTypes";
import type { WireAssetCriteria, WireCandidatesPage } from "./basketWire";
import type { AssetClass } from "./types";

const enc = encodeURIComponent;

/** Linhas por página da régua: a classe inteira cabe numa (o universo de FIIs tem ~280). */
export const CANDIDATES_PAGE_SIZE = 500;

/**
 * A regra "só para ver": os ajustes da tela que ainda não foram guardados vão
 * na consulta e mudam a cesta sem gravar (como o prazo de Estratégias).
 */
export type BasketDraft = BasketSettings | null;

/** Linhas por página da régua na página Cesta: 50, com a paginação nomeada ("51–100 de 103"). */
export const RULER_PAGE_SIZE = 50;

/** O que vai na consulta além da classe e do objetivo: a página, os filtros e a regra "só para ver". */
type CandidatesOptions = { page: number; pageSize: number; draft: BasketDraft; filter: RulerFilter };

const FILTER_KEYS = ["answers", "payer", "holding", "status", "order"] as const;

/** Os filtros fora do padrão vão na consulta; o padrão não vai (o servidor de antes recusaria o parâmetro). */
function setFilter(params: URLSearchParams, filter: RulerFilter) {
  for (const key of FILTER_KEYS) {
    if (filter[key] !== OPEN_FILTER[key]) params.set(key, filter[key]);
  }
  if (filter.reason) params.set("reason", filter.reason);
  const q = filter.q.trim();
  if (q) params.set("q", q);
}

function candidatesPath(assetClass: AssetClass, objectiveId: string | null, options: CandidatesOptions): string {
  const params = new URLSearchParams({ class: assetClass, page: String(options.page), page_size: String(options.pageSize) });
  if (objectiveId) params.set("objective_id", objectiveId);
  const draft = options.draft;
  if (draft) {
    params.set("basket_size", String(draft.basket_size));
    params.set("min_liquidity", String(draft.min_liquidity));
    params.set("max_per_segment", String(draft.max_per_segment));
  }
  setFilter(params, options.filter);
  return scoped(`/strategies/candidates?${params.toString()}`);
}

/** B3 pelo `/market/assets`; EUA pelo `/market/us`, com a classe (REIT ou ação) quando a tela sabe. */
function criteriaPath(symbol: string, market: CriteriaMarket, assetClass?: AssetClass): string {
  if (market === "b3") return `/market/assets/${enc(symbol)}/criteria`;
  const query = assetClass === "us_reits" || assetClass === "intl_stocks" ? `?class=${assetClass}` : "";
  return `/market/us/${enc(symbol)}/criteria${query}`;
}

export const basketApi = {
  candidates: async (assetClass: AssetClass, objectiveId: string | null, page = 1, draft: BasketDraft = null) =>
    candidatesPageOf(
      await request<WireCandidatesPage>("GET", candidatesPath(assetClass, objectiveId, { page, pageSize: CANDIDATES_PAGE_SIZE, draft, filter: OPEN_FILTER })),
    ),
  /** Uma página da régua com os filtros (a página Cesta): 50 linhas, as contagens da classe em `facets`. */
  ruler: async (assetClass: AssetClass, objectiveId: string | null, filter: RulerFilter, page: number, draft: BasketDraft = null) =>
    candidatesPageOf(await request<WireCandidatesPage>("GET", candidatesPath(assetClass, objectiveId, { page, pageSize: RULER_PAGE_SIZE, draft, filter }))),
  /** Só os membros da cesta (`status=members`), sem baixar a régua: "A cesta de hoje" e "Para estudar". */
  members: async (assetClass: AssetClass, objectiveId: string | null, draft: BasketDraft = null) =>
    candidatesPageOf(
      await request<WireCandidatesPage>(
        "GET",
        candidatesPath(assetClass, objectiveId, { page: 1, pageSize: CANDIDATES_PAGE_SIZE, draft, filter: { ...OPEN_FILTER, status: "members" } }),
      ),
    ),
  /** Os números da cesta são da pessoa: rota sem prefixo de carteira. */
  settings: () => request<BasketSettings>("GET", "/settings/strategy"),
  saveSettings: (settings: BasketSettings) => request<BasketSettings>("PUT", "/settings/strategy", settings),
  /** A folha "De onde vem": B3 pelo `/market/assets`, EUA pelo `/market/us`. */
  criteria: async (symbol: string, market: CriteriaMarket, assetClass?: AssetClass): Promise<AssetCriteria> =>
    assetCriteriaOf(await request<WireAssetCriteria>("GET", criteriaPath(symbol, market, assetClass))),
};

/**
 * As chaves do cache. A régua fica debaixo de `strategyKeys.all`: registrar um
 * aporte (o papel entra na carteira) refaz a régua junto com os caminhos.
 */
export const basketKeys = {
  candidates: (assetClass: AssetClass, objectiveId: string | null, draft: BasketDraft = null) =>
    [...strategyKeys.all, "candidates", assetClass, objectiveId, draft] as const,
  /** Uma página da régua: classe, objetivo, filtros (a busca já assentada) e página; a regra "só para ver" junto. */
  ruler: (assetClass: AssetClass, objectiveId: string | null, filter: RulerFilter, page: number, draft: BasketDraft = null) =>
    [...strategyKeys.all, "ruler", assetClass, objectiveId, filter, page, draft] as const,
  members: (assetClass: AssetClass, objectiveId: string | null, draft: BasketDraft = null) => [...strategyKeys.all, "members", assetClass, objectiveId, draft] as const,
  settings: ["basket-settings"] as const,
  criteria: (symbol: string, market: CriteriaMarket) => ["market", "criteria", market, symbol] as const,
};

/** A régua inteira de uma classe: as páginas seguintes, se houver, vêm na mesma consulta. */
async function allPages(assetClass: AssetClass, objectiveId: string | null, draft: BasketDraft): Promise<CandidatesPage> {
  const first = await basketApi.candidates(assetClass, objectiveId, 1, draft);
  const pages = Math.ceil(first.total / first.page_size);
  const rest = await Promise.all(Array.from({ length: Math.max(0, pages - 1) }, (_, i) => basketApi.candidates(assetClass, objectiveId, i + 2, draft)));
  return { ...first, rows: [...first.rows, ...rest.flatMap((page) => page.rows)] };
}

function candidatesQuery(assetClass: AssetClass, objectiveId: string | null, draft: BasketDraft) {
  return {
    queryKey: basketKeys.candidates(assetClass, objectiveId, draft),
    queryFn: () => allPages(assetClass, objectiveId, draft),
    staleTime: 60_000,
    retry: false,
    placeholderData: keepPreviousData,
  };
}

/** A régua inteira de uma classe. */
export function useCandidates(assetClass: AssetClass, objectiveId: string | null, draft: BasketDraft = null, enabled = true) {
  return useQuery({ ...candidatesQuery(assetClass, objectiveId, draft), enabled });
}

/** A régua de várias classes de uma vez (a visão 7 e a linha do Aportar), na ordem pedida. */
export function useBasketPages(classes: readonly AssetClass[], objectiveId: string | null, draft: BasketDraft = null, enabled = true) {
  return useQueries({ queries: classes.map((c) => ({ ...candidatesQuery(c, objectiveId, draft), enabled })) });
}

/** Quanto a busca espera a pessoa parar de digitar antes de consultar. */
export const SEARCH_DEBOUNCE_MS = 300;

/** A página de cada classe: a classe à vista na página escolhida, as outras na primeira (só a contagem delas importa). */
export type RulerPage = { active: AssetClass | null; page: number };

/**
 * A régua da página Cesta: uma consulta paginada por classe, com os filtros
 * (chave: classe, objetivo, filtros e página). As outras classes vêm na
 * primeira página, para o seletor dizer quantas passam em cada uma. A busca
 * vai assentada (`SEARCH_DEBOUNCE_MS`): digitar não dispara uma consulta por
 * tecla. Trocar filtro ou página mantém as linhas de antes na tela até as
 * novas chegarem.
 */
export function useBasketRuler(
  classes: readonly AssetClass[],
  objectiveId: string | null,
  filter: RulerFilter,
  at: RulerPage,
  draft: BasketDraft = null,
  enabled = true,
) {
  const q = useDebouncedValue(filter.q.trim(), SEARCH_DEBOUNCE_MS);
  const settled: RulerFilter = { ...filter, q };
  return useQueries({
    queries: classes.map((c) => {
      const page = c === at.active ? at.page : 1;
      return {
        queryKey: basketKeys.ruler(c, objectiveId, settled, page, draft),
        queryFn: () => basketApi.ruler(c, objectiveId, settled, page, draft),
        staleTime: 60_000,
        retry: false,
        placeholderData: keepPreviousData,
        enabled,
      };
    }),
  });
}

/**
 * Só os membros da cesta de cada classe (`status=members`): para o Aportar
 * dizer "A cesta de hoje" e montar "Para estudar" sem baixar a régua inteira,
 * e para a lista "Membros da cesta" da página Cesta (com a regra "só para ver").
 */
export function useBasketMembers(classes: readonly AssetClass[], objectiveId: string | null, draft: BasketDraft = null, enabled = true) {
  return useQueries({
    queries: classes.map((c) => ({
      queryKey: basketKeys.members(c, objectiveId, draft),
      queryFn: () => basketApi.members(c, objectiveId, draft),
      staleTime: 60_000,
      retry: false,
      enabled,
    })),
  });
}

export function useBasketSettings() {
  return useQuery({ queryKey: basketKeys.settings, queryFn: basketApi.settings, staleTime: 5 * 60_000, retry: false });
}

/** Trocar um ajuste refaz a régua e os caminhos (a cesta muda). */
export function useSaveBasketSettings() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: basketApi.saveSettings,
    onSuccess: (saved) => {
      client.setQueryData(basketKeys.settings, saved);
      return client.invalidateQueries({ queryKey: strategyKeys.all });
    },
  });
}

/** A folha "De onde vem" de um papel, dentro ou fora da carteira. */
export function useAssetCriteria(symbol: string, market: CriteriaMarket, enabled = true, assetClass?: AssetClass) {
  return useQuery({
    queryKey: basketKeys.criteria(symbol, market),
    queryFn: () => basketApi.criteria(symbol, market, assetClass),
    enabled: enabled && symbol.length > 0,
    staleTime: 5 * 60_000,
    retry: false,
  });
}
