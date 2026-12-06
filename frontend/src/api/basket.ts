import { keepPreviousData, useMutation, useQueries, useQuery, useQueryClient } from "@tanstack/react-query";
import { request } from "./client";
import { scoped } from "./scope";
import { strategyKeys } from "./strategy";
import { assetCriteriaOf, candidatesPageOf } from "./basketAdapter";
import type { AssetCriteria, BasketSettings, CandidatesPage, CriteriaMarket } from "./basketTypes";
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

function candidatesPath(assetClass: AssetClass, objectiveId: string | null, page: number, draft: BasketDraft): string {
  const params = new URLSearchParams({ class: assetClass, page: String(page), page_size: String(CANDIDATES_PAGE_SIZE) });
  if (objectiveId) params.set("objective_id", objectiveId);
  if (draft) {
    params.set("basket_size", String(draft.basket_size));
    params.set("min_liquidity", String(draft.min_liquidity));
    params.set("max_per_segment", String(draft.max_per_segment));
  }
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
    candidatesPageOf(await request<WireCandidatesPage>("GET", candidatesPath(assetClass, objectiveId, page, draft))),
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
