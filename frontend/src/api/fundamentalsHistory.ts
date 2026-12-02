import { useQuery } from "@tanstack/react-query";
import { request } from "./client";
import type { FundamentalsHistory, HoldingView } from "./fundamentalsHistoryTypes";

/** A classe que diz se o símbolo é companhia (ação) ou FII. */
export type HistoryClass = "br_stocks" | "br_reits" | "intl_stocks" | "us_reits";

export const fundamentalsHistoryApi = {
  history: (symbol: string, assetClass: HistoryClass) =>
    request<FundamentalsHistory>(
      "GET",
      `/fundamentals/history?symbol=${encodeURIComponent(symbol)}&class=${assetClass}`,
    ),
  holding: (symbol: string) => request<HoldingView>("GET", `/fundamentals/holding?symbol=${encodeURIComponent(symbol)}`),
};

export const fundamentalsHistoryKeys = {
  history: (symbol: string, assetClass: HistoryClass) => ["fundamentals", "history", symbol, assetClass] as const,
  holding: (symbol: string) => ["fundamentals", "holding", symbol] as const,
};

/** O histórico ano a ano de um símbolo. A CVM publica uma vez por dia: dez minutos de cache. */
export function useFundamentalsHistory(symbol: string, assetClass: HistoryClass) {
  return useQuery({
    queryKey: fundamentalsHistoryKeys.history(symbol, assetClass),
    queryFn: () => fundamentalsHistoryApi.history(symbol, assetClass),
    staleTime: 10 * 60_000,
    retry: false,
  });
}

/** O desconto de holding de um símbolo (a cotação de agora: um minuto de cache). */
export function useHoldingDiscount(symbol: string, enabled: boolean) {
  return useQuery({
    queryKey: fundamentalsHistoryKeys.holding(symbol),
    queryFn: () => fundamentalsHistoryApi.holding(symbol),
    staleTime: 60_000,
    retry: false,
    enabled,
  });
}
