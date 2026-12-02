import { useQuery } from "@tanstack/react-query";
import { request } from "./client";
import type { UsAsset } from "./usFundamentalsTypes";

export const usFundamentalsApi = {
  asset: (symbol: string) => request<UsAsset>("GET", `/market/us/${encodeURIComponent(symbol)}`),
};

/**
 * O cabeçalho da página de um papel dos EUA. Abrir pede a leitura da SEC: a
 * tarefa lê em até um minuto, então a página confere de novo a cada 30 s.
 */
export function useUsAsset(symbol: string) {
  return useQuery({
    queryKey: ["market", "us", symbol] as const,
    queryFn: () => usFundamentalsApi.asset(symbol),
    enabled: symbol.length > 0,
    staleTime: 15_000,
    refetchInterval: 30_000,
    retry: false,
  });
}
