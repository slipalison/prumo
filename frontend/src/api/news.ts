import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { request } from "./client";
import { scoped } from "./scope";
import type { MagicNumberInputs, News, NewsOrder } from "./newsTypes";

/** `?symbol=…&sort=…&direction=…`, só com o que há. */
function newsQuery(symbol: string | null, order: NewsOrder | null): string {
  const params = new URLSearchParams();
  if (symbol) params.set("symbol", symbol);
  if (order) {
    params.set("sort", order.sort);
    params.set("direction", order.direction);
  }
  const text = params.toString();
  return text ? `?${text}` : "";
}

export const newsApi = {
  list: (symbol: string | null, order: NewsOrder | null = null) => request<News>("GET", scoped(`/news${newsQuery(symbol, order)}`)),
  magicNumber: (symbol: string) => request<MagicNumberInputs>("GET", scoped(`/fii/magic-number?symbol=${encodeURIComponent(symbol)}`)),
};

export const newsKeys = {
  all: ["news"] as const,
  list: (symbol: string | null) => ["news", "list", symbol] as const,
  sorted: (symbol: string | null, order: NewsOrder | null) => ["news", "list", symbol, order?.sort ?? null, order?.direction ?? null] as const,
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

/**
 * As manchetes de Agenda › Notícias, na ordem pedida (o servidor ordena antes
 * de cortar nas 100). Trocar a ordem ou o ativo não pisca para vazio: a lista
 * anterior fica até a nova chegar.
 */
export function useSortedNews(symbol: string | null, order: NewsOrder | null) {
  return useQuery({
    queryKey: newsKeys.sorted(symbol, order),
    queryFn: () => newsApi.list(symbol, order),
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
