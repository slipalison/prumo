import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { request } from "./client";
import { scoped } from "./scope";
import type { MagicNumberInputs, News, NewsListKey, NewsOrder } from "./newsTypes";

/** O que `GET /news` recebe: uma lista ou um ticker (o servidor recusa os dois juntos). */
export type NewsAsk = {
  list?: NewsListKey;
  symbol?: string | null;
  order?: NewsOrder | null;
  /** No máximo tantas manchetes por ticker, para um ativo não tomar a lista. */
  perSymbol?: number;
  limit?: number;
};

/** `?symbol=…&sort=…&direction=…`, só com o que há; com um ticker, a lista não vai. */
function newsQuery({ list, symbol, order, perSymbol, limit }: NewsAsk): string {
  const params = new URLSearchParams();
  if (symbol) params.set("symbol", symbol);
  else if (list) params.set("list", list);
  if (order) {
    params.set("sort", order.sort);
    params.set("direction", order.direction);
  }
  if (perSymbol !== undefined) params.set("per_symbol", String(perSymbol));
  if (limit !== undefined) params.set("limit", String(limit));
  const text = params.toString();
  return text ? `?${text}` : "";
}

export const newsApi = {
  list: (ask: NewsAsk) => request<News>("GET", scoped(`/news${newsQuery(ask)}`)),
  magicNumber: (symbol: string) => request<MagicNumberInputs>("GET", scoped(`/fii/magic-number?symbol=${encodeURIComponent(symbol)}`)),
};

export const newsKeys = {
  all: ["news"] as const,
  symbol: (symbol: string) => ["news", "symbol", symbol] as const,
  list: (list: NewsListKey) => ["news", "list", list] as const,
  sorted: (list: NewsListKey, symbol: string | null, order: NewsOrder | null) =>
    ["news", "list", list, symbol, order?.sort ?? null, order?.direction ?? null] as const,
  front: (list: NewsListKey) => ["news", "front", list] as const,
  magic: (symbol: string) => ["news", "magic", symbol] as const,
};

/**
 * As manchetes de um ticker. O servidor só lê o que a tarefa já guardou, e ela
 * confere a cada 6 horas: cinco minutos de cache bastam. Falha aqui não
 * atrapalha a tela (a lista só não vem).
 */
export function useNews(symbol: string) {
  return useQuery({
    queryKey: newsKeys.symbol(symbol),
    queryFn: () => newsApi.list({ symbol }),
    placeholderData: keepPreviousData,
    staleTime: 5 * 60_000,
    retry: false,
  });
}

/**
 * As manchetes de Agenda › Notícias, na lista e na ordem pedidas (o servidor
 * ordena antes de cortar nas 100). Trocar a ordem, a lista ou o ativo não pisca
 * para vazio: a lista anterior fica até a nova chegar.
 */
export function useSortedNews(list: NewsListKey, symbol: string | null, order: NewsOrder | null) {
  return useQuery({
    queryKey: newsKeys.sorted(list, symbol, order),
    queryFn: () => newsApi.list({ list, symbol, order }),
    placeholderData: keepPreviousData,
    staleTime: 5 * 60_000,
    retry: false,
  });
}

/** Quantas o Início pede por lista: o dobro do que mostra (a do mercado mostra duas a mais), para sobrar depois de tirar as repetidas. */
const FRONT_LIMIT: Record<NewsListKey, number> = { holdings: 8, follows: 8, market: 12 };
/** Quantas por ativo no Início: um papel em evidência não toma a lista. */
const FRONT_PER_SYMBOL = 2;

/** Enquanto a primeira busca da fonte não acaba, de quanto em quanto tempo olhar de novo. */
const FIRST_SEARCH_POLL_MS = 60_000;

/** As manchetes mais novas de uma lista, para o Início. */
export function useFrontNews(list: NewsListKey) {
  return useQuery({
    queryKey: newsKeys.front(list),
    queryFn: () => newsApi.list({ list, perSymbol: FRONT_PER_SYMBOL, limit: FRONT_LIMIT[list] }),
    staleTime: 5 * 60_000,
    // "Elas aparecem aqui em alguns minutos": sem isto, só recarregando a página.
    refetchInterval: ({ state }) => (state.data?.updated === null ? FIRST_SEARCH_POLL_MS : false),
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
