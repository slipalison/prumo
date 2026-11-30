import { useQuery } from "@tanstack/react-query";
import { request } from "./client";
import type { FundProperties } from "./fundPropertiesTypes";

export const fundPropertiesApi = {
  get: (symbol: string) => request<FundProperties>("GET", `/funds/${encodeURIComponent(symbol)}/properties`),
};

export const fundPropertiesKeys = {
  of: (symbol: string) => ["fund-properties", symbol] as const,
};

/**
 * Os imóveis de um FII, pelo símbolo. A CVM publica uma vez por dia: cinco
 * minutos de cache bastam, como nos fundamentos. `enabled` fica falso para o
 * que não é FII (a seção nem monta).
 */
export function useFundProperties(symbol: string | null, enabled = true) {
  return useQuery({
    queryKey: fundPropertiesKeys.of(symbol ?? ""),
    queryFn: () => fundPropertiesApi.get(symbol ?? ""),
    enabled: enabled && symbol !== null,
    staleTime: 5 * 60_000,
    retry: false,
  });
}
