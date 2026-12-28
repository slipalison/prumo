import { keepPreviousData, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { request } from "./client";
import type { AssetMovement, MarketMovements, MarketMovers, MovementNews, NewsScope, NewsWindow, PortfolioMovement } from "./movementTypes";
import { scoped } from "./scope";

const enc = encodeURIComponent;

/** O bloco de hoje pede de novo a cada minuto, com o pregão aberto. */
export const LIVE_REFRESH_MS = 60_000;
/** Enquanto o servidor busca as manchetes, os comunicados ou o preço de um papel que ninguém segue, a tela pergunta de novo. */
export const SEARCH_POLL_MS = 2_500;
/** Quantas perguntas seguidas (uns 40 segundos); a busca que demora mais é perguntada com calma. */
export const SEARCH_POLL_LIMIT = 16;
export const NEWS_SLOW_POLL_MS = 30_000;
/** Sem pregão aberto, a leitura nova chega uma vez por dia: basta olhar de vez em quando. */
const IDLE_REFRESH_MS = 5 * 60_000;

/** Quantas altas e quantas baixas da bolsa o Início mostra. */
export const MOVERS_SHOWN = 3;
/** O corte de liquidez delas, em R$ de volume normal por dia: sem ele, papel de poucos negócios domina a lista. */
export const MOVERS_MIN_VOLUME = 1_000_000;

export type NewsQuery = { session: string; scope: NewsScope; window: NewsWindow };

export const movementApi = {
  asset: (symbol: string) => request<AssetMovement>("GET", `/market/assets/${enc(symbol)}/movement`),
  news: (symbol: string, { session, scope, window }: NewsQuery) =>
    request<MovementNews>("GET", `/market/assets/${enc(symbol)}/movement/news?session=${enc(session)}&scope=${scope}&window=${window}`),
  market: (session: string | null) => request<MarketMovements>("GET", scoped(session ? `/market/movements?session=${enc(session)}` : "/market/movements")),
  movers: () => request<MarketMovers>("GET", scoped(`/market/movers?limit=${MOVERS_SHOWN}&min_normal_volume=${MOVERS_MIN_VOLUME}`)),
  portfolio: () => request<PortfolioMovement>("GET", scoped("/portfolio/movement")),
};

export const movementKeys = {
  all: ["movement"] as const,
  asset: (symbol: string) => ["movement", "asset", symbol] as const,
  news: (symbol: string, query: NewsQuery) => ["movement", "news", symbol, query.session, query.scope, query.window] as const,
  market: (session: string | null) => ["movement", "market", session ?? "last"] as const,
  movers: ["movement", "movers"] as const,
  portfolio: ["movement", "portfolio"] as const,
};

/** De quanto em quanto tempo pedir de novo: a cada minuto com o pregão aberto ou à espera do arquivo. */
function refreshEvery(state: "open" | "awaiting_file" | "idle" | undefined): number {
  return state === "open" || state === "awaiting_file" ? LIVE_REFRESH_MS : IDLE_REFRESH_MS;
}

/** O papel que ninguém segue: o servidor começou a acompanhá-lo e o preço de hoje ainda não chegou. */
const awaitsPrice = (movement: AssetMovement | undefined) => movement?.live?.status === "not_tracked";

/** Quantas perguntas seguidas voltaram sem o preço de hoje (`asked`), e até que resposta da consulta a conta foi. */
export type PriceWait = { symbol: string; answers: number; asked: number };

/**
 * A conta depois de mais uma resposta, certa ou não. São perguntas seguidas, e
 * não as da vida inteira da consulta: a marca do servidor vence em 3 minutos
 * sem pedido, e quem deixa a aba escondida e volta espera do começo.
 */
export function countWait(wait: PriceWait, symbol: string, answers: number, movement: AssetMovement | undefined): PriceWait {
  if (!awaitsPrice(movement)) return { symbol, answers, asked: 0 };
  const goes = wait.symbol === symbol && wait.asked > 0;
  return { symbol, answers, asked: goes ? wait.asked + answers - wait.answers : 1 };
}

/** De quanto em quanto tempo perguntar de novo pelo papel: rápido só enquanto o preço de hoje está a caminho. */
export function assetPoll(movement: AssetMovement | undefined, asked: number): number {
  return awaitsPrice(movement) && asked < SEARCH_POLL_LIMIT ? SEARCH_POLL_MS : refreshEvery(movement?.session_state.state);
}

/** Quantas perguntas da consulta já voltaram, com resposta ou com erro. */
const answersOf = (state: { dataUpdateCount: number; errorUpdateCount: number } | undefined) => (state?.dataUpdateCount ?? 0) + (state?.errorUpdateCount ?? 0);

/**
 * O movimento de um papel: os 60 pregões e o bloco de hoje (com a aba
 * escondida, nada é pedido). `overdue`: o preço de hoje não chegou nas
 * perguntas rápidas, e daqui em diante a página pergunta a cada minuto.
 */
export function useAssetMovement(symbol: string, enabled = true) {
  const client = useQueryClient();
  const [wait, setWait] = useState<PriceWait>({ symbol, answers: 0, asked: 0 });
  const query = useQuery({
    queryKey: movementKeys.asset(symbol),
    queryFn: () => movementApi.asset(symbol),
    enabled: enabled && symbol.length > 0,
    staleTime: 30_000,
    refetchInterval: ({ state }) => assetPoll(state.data, wait.asked),
    // A resposta igual à anterior e a falha também contam: sem isto a tela não redesenha com elas.
    notifyOnChangeProps: "all",
    retry: false,
  });
  const answers = answersOf(client.getQueryState(movementKeys.asset(symbol)));
  if (wait.symbol !== symbol || wait.answers !== answers) setWait(countWait(wait, symbol, answers, query.data));
  return { query, overdue: wait.asked >= SEARCH_POLL_LIMIT };
}

const isSearching = (news: MovementNews | undefined) => news?.headlines.status === "searching" || news?.documents.status === "searching";

/** De quanto em quanto tempo perguntar de novo: a frase "Buscando…" só vale enquanto a tela pergunta. */
export function newsPoll(news: MovementNews | undefined, answers: number): number | false {
  if (!isSearching(news)) return false;
  return answers < SEARCH_POLL_LIMIT ? SEARCH_POLL_MS : NEWS_SLOW_POLL_MS;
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

/** As maiores altas e baixas da bolsa no último pregão fechado. */
export function useMarketMovers() {
  return useQuery({
    queryKey: movementKeys.movers,
    queryFn: movementApi.movers,
    staleTime: 60_000,
    refetchInterval: (query) => refreshEvery(query.state.data?.session_state.state),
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
