import { useQuery } from "@tanstack/react-query";
import { request } from "./client";
import { scoped } from "./scope";
import type { MarketReferences, PageReferenceGap, UsReferences } from "./priceReferencesTypes";

const enc = encodeURIComponent;

/*
 * As referências da página ficam no prefixo da carteira: o teto que a linha
 * final mostra é o da carteira escolhida (em "Todas", nenhum).
 */
export const priceReferencesApi = {
  b3: (symbol: string) => request<MarketReferences>("GET", scoped(`/market/assets/${enc(symbol)}/references`)),
  us: (symbol: string) => request<UsReferences>("GET", scoped(`/market/us/${enc(symbol)}/references`)),
};

export const priceReferencesKeys = {
  all: ["priceReferences"] as const,
  b3: (symbol: string) => ["priceReferences", "b3", symbol] as const,
  us: (symbol: string) => ["priceReferences", "us", symbol] as const,
};

/** Os motivos de "ainda não" (a leitura foi pedida): enquanto houver um, a tela confere de novo a cada 30 s. */
const PENDING_GAPS: ReadonlySet<PageReferenceGap> = new Set(["dividends_pending", "fundamentals_pending"]);
const PENDING_POLL_MS = 30_000;

function pendingB3(refs: MarketReferences | undefined): boolean {
  if (!refs) return false;
  const values = refs.stock ? [refs.stock.bazin, refs.stock.graham] : [refs.fund?.nav, refs.fund?.fund_yield];
  return values.some((value) => value?.gap != null && PENDING_GAPS.has(value.gap));
}

function pendingUs(refs: UsReferences | undefined): boolean {
  if (!refs) return false;
  if (refs.sec_reason === "pending") return true;
  return [refs.bazin, refs.graham].some((value) => value.gap !== null && PENDING_GAPS.has(value.gap));
}

/** As referências de preço de um papel da B3, na carteira ou não (sai junto com o topo da página). */
export function useMarketReferences(symbol: string) {
  return useQuery({
    queryKey: priceReferencesKeys.b3(symbol),
    queryFn: () => priceReferencesApi.b3(symbol),
    enabled: symbol.length > 0,
    staleTime: 30_000,
    refetchInterval: (q) => (pendingB3(q.state.data) ? PENDING_POLL_MS : false),
    retry: false,
  });
}

/** As referências de preço de um papel dos EUA, em dólar. */
export function useUsReferences(symbol: string) {
  return useQuery({
    queryKey: priceReferencesKeys.us(symbol),
    queryFn: () => priceReferencesApi.us(symbol),
    enabled: symbol.length > 0,
    staleTime: 30_000,
    refetchInterval: (q) => (pendingUs(q.state.data) ? PENDING_POLL_MS : false),
    retry: false,
  });
}
