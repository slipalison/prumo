import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { request } from "./client";
import type { AssetMovement, MarketMovements, MovementNews, NewsScope, NewsWindow, PortfolioMovement } from "./movementTypes";
import { scoped } from "./scope";

const enc = encodeURIComponent;

/** O bloco de hoje pede de novo a cada minuto, com o pregão aberto. */
export const LIVE_REFRESH_MS = 60_000;
/** Enquanto o servidor busca as manchetes ou os comunicados, a tela pergunta de novo. */
export const NEWS_POLL_MS = 2_500;
/** Quantas perguntas seguidas (uns 40 segundos); a busca que demora mais é perguntada com calma. */
export const NEWS_POLL_LIMIT = 16;
export const NEWS_SLOW_POLL_MS = 30_000;
/** Sem pregão aberto, a leitura nova chega uma vez por dia: basta olhar de vez em quando. */
const IDLE_REFRESH_MS = 5 * 60_000;

export type NewsQuery = { session: string; scope: NewsScope; window: NewsWindow };

export const movementApi = {
  asset: (symbol: string) => request<AssetMovement>("GET", `/market/assets/${enc(symbol)}/movement`),
  news: (symbol: string, { session, scope, window }: NewsQuery) =>
    request<MovementNews>("GET", `/market/assets/${enc(symbol)}/movement/news?session=${enc(session)}&scope=${scope}&window=${window}`),
  market: (session: string | null) => request<MarketMovements>("GET", scoped(session ? `/market/movements?session=${enc(session)}` : "/market/movements")),
  portfolio: () => request<PortfolioMovement>("GET", scoped("/portfolio/movement")),
};

export const movementKeys = {
  all: ["movement"] as const,
  asset: (symbol: string) => ["movement", "asset", symbol] as const,
  news: (symbol: string, query: NewsQuery) => ["movement", "news", symbol, query.session, query.scope, query.window] as const,
  market: (session: string | null) => ["movement", "market", session ?? "last"] as const,
  portfolio: ["movement", "portfolio"] as const,
};

/** De quanto em quanto tempo pedir de novo: a cada minuto com o pregão aberto ou à espera do arquivo. */
function refreshEvery(state: "open" | "awaiting_file" | "idle" | undefined): number {
  return state === "open" || state === "awaiting_file" ? LIVE_REFRESH_MS : IDLE_REFRESH_MS;
}

/** O movimento de um papel: os 60 pregões e o bloco de hoje (com a aba escondida, nada é pedido). */
export function useAssetMovement(symbol: string, enabled = true) {
  return useQuery({
    queryKey: movementKeys.asset(symbol),
    queryFn: () => movementApi.asset(symbol),
    enabled: enabled && symbol.length > 0,
    staleTime: 30_000,
    refetchInterval: (query) => refreshEvery(query.state.data?.session_state.state),
    retry: false,
  });
}

const isSearching = (news: MovementNews | undefined) => news?.headlines.status === "searching" || news?.documents.status === "searching";

/** De quanto em quanto tempo perguntar de novo: a frase "Buscando…" só vale enquanto a tela pergunta. */
export function newsPoll(news: MovementNews | undefined, answers: number): number | false {
  if (!isSearching(news)) return false;
  return answers < NEWS_POLL_LIMIT ? NEWS_POLL_MS : NEWS_SLOW_POLL_MS;
}

/** As manchetes e os comunicados perto de um pregão; `searching` pergunta de novo até a busca terminar. */
export function useMovementNews(symbol: string, query: NewsQuery, enabled = true) {
  return useQuery({
    queryKey: movementKeys.news(symbol, query),
    queryFn: () => movementApi.news(symbol, query),
    enabled: enabled && symbol.length > 0,
    staleTime: 5 * 60_000,
    refetchInterval: ({ state }) => newsPoll(state.data, state.dataUpdateCount),
    placeholderData: keepPreviousData,
    retry: false,
  });
}

/** O pregão inteiro da bolsa. Trocar de pregão mantém o anterior na tela até o novo chegar. */
export function useMarketMovements(session: string | null) {
  return useQuery({
    queryKey: movementKeys.market(session),
    queryFn: () => movementApi.market(session),
    staleTime: 60_000,
    refetchInterval: (query) => refreshEvery(query.state.data?.session_state.state),
    placeholderData: keepPreviousData,
    retry: false,
  });
}

/** O bloco da Carteira. */
export function usePortfolioMovement(enabled = true) {
  return useQuery({
    queryKey: movementKeys.portfolio,
    queryFn: movementApi.portfolio,
    enabled,
    staleTime: 60_000,
    refetchInterval: IDLE_REFRESH_MS,
    retry: false,
  });
}
