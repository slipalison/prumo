import { useQuery, useQueryClient } from "@tanstack/react-query";
import { request } from "./client";
import type { MarketProfile, UsProfile } from "./assetProfileTypes";

const enc = encodeURIComponent;

export const assetProfileApi = {
  b3: (symbol: string) => request<MarketProfile>("GET", `/market/assets/${enc(symbol)}/profile`),
  us: (symbol: string) => request<UsProfile>("GET", `/market/us/${enc(symbol)}/profile`),
};

export const assetProfileKeys = {
  all: ["assetProfile"] as const,
  b3: (symbol: string) => ["assetProfile", "b3", symbol] as const,
  us: (symbol: string) => ["assetProfile", "us", symbol] as const,
};

/** Enquanto a primeira leitura não chega, a tela pede de novo a cada 5 s, por até 1 minuto (12 vezes). */
export const PROFILE_POLL_MS = 5_000;
export const PROFILE_POLLS = 12;

type WithStatus = { status: string };

/**
 * O cadastro e a espera: `gaveUp` quando a leitura pedida não chegou em 1
 * minuto (a tela diz que não conseguiu e oferece "Tentar de novo", que recomeça
 * a espera do zero).
 */
function useProfile<T extends WithStatus>(key: readonly unknown[], fetcher: () => Promise<T>, enabled: boolean) {
  const client = useQueryClient();
  const query = useQuery({
    queryKey: key,
    queryFn: fetcher,
    enabled,
    // O cadastro muda por dia: dez minutos sem pedir de novo, fora a espera da primeira leitura.
    staleTime: 10 * 60_000,
    refetchInterval: (q) => (q.state.data?.status === "pending" && q.state.dataUpdateCount <= PROFILE_POLLS ? PROFILE_POLL_MS : false),
    retry: false,
  });
  const updates = client.getQueryState(key)?.dataUpdateCount ?? 0;
  const gaveUp = query.data?.status === "pending" && updates > PROFILE_POLLS;
  const retry = () => void client.resetQueries({ queryKey: key, exact: true });
  return { query, gaveUp, retry };
}

/** "A empresa" / "O fundo" de um papel da B3 (sai junto com o topo da página: só precisa do símbolo). */
export function useMarketProfile(symbol: string) {
  return useProfile(assetProfileKeys.b3(symbol), () => assetProfileApi.b3(symbol), symbol.length > 0);
}

/** "A empresa" de um papel dos EUA (SEC primeiro, Yahoo de reserva, tudo pelo servidor). */
export function useUsProfile(symbol: string) {
  return useProfile(assetProfileKeys.us(symbol), () => assetProfileApi.us(symbol), symbol.length > 0);
}
