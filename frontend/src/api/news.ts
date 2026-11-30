import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { request } from "./client";
import { scoped } from "./scope";
import type { MagicNumberInputs, News } from "./newsTypes";

export const newsApi = {
  list: (symbol: string | null) =>
    request<News>("GET", scoped(symbol ? `/news?symbol=${encodeURIComponent(symbol)}` : "/news")),
  magicNumber: (symbol: string) => request<MagicNumberInputs>("GET", scoped(`/fii/magic-number?symbol=${encodeURIComponent(symbol)}`)),
};

export const newsKeys = {
  all: ["news"] as const,
  list: (symbol: string | null) => ["news", "list", symbol] as const,
  magic: (symbol: string) => ["news", "magic", symbol] as const,
};

/**
 * As manchetes dos ativos da carteira (`symbol` `null`) ou de um ticker. O
 * servidor só lê o que a tarefa já guardou, e ela confere a cada 6 horas: cinco
 * minutos de cache bastam. Falha aqui não atrapalha a tela (a lista só não vem).
 */
export function useNews(symbol: string | null) {
  return useQuery({
    queryKey: newsKeys.list(symbol),
    queryFn: () => newsApi.list(symbol),
    placeholderData: keepPreviousData,
    staleTime: 5 * 60_000,
    retry: false,
  });
}

/** O preço, o último rendimento por cota e as cotas da pessoa, de um FII. */
export function useMagicNumberInputs(symbol: string | null) {
  return useQuery({
    queryKey: newsKeys.magic(symbol ?? ""),
    queryFn: () => newsApi.magicNumber(symbol ?? ""),
    enabled: symbol !== null,
    staleTime: 60_000,
    retry: false,
  });
}
