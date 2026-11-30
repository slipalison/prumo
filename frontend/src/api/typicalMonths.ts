import { useQuery } from "@tanstack/react-query";
import { request } from "./client";
import { scoped } from "./scope";
import { incomeKeys } from "./incomeQueries";
import type { TypicalMonths, TypicalTarget } from "./typicalMonthsTypes";

const query = (target: TypicalTarget) => {
  const params = new URLSearchParams({ symbol: target.symbol, asset_class: target.assetClass });
  if (target.listedOnB3) params.set("listed_on_b3", "true");
  return params.toString();
};

export const typicalMonthsApi = {
  /** Sem alvo, os ativos da carteira que pagam provento; com ele, um ativo qualquer. */
  get: (target?: TypicalTarget) =>
    request<TypicalMonths>("GET", scoped(target ? `/income/typical-months?${query(target)}` : "/income/typical-months")),
};

/** Debaixo de `incomeKeys.all`: lançar ou apagar um provento, ou mexer num ativo, recarrega. */
export const typicalMonthsKeys = {
  of: (target?: TypicalTarget) => [...incomeKeys.all, "typical-months", target ?? "portfolio"] as const,
};

/** Quantas vezes a tela pergunta de novo enquanto o servidor busca o histórico. */
const MAX_POLLS = 6;
const POLL_EVERY = 5000;

/**
 * Os meses em que costuma pagar, da carteira ou de um ativo. O histórico de um ativo
 * novo chega em segundo plano: enquanto algum vem `pending`, a tela pergunta de novo a
 * cada 5 s, até 6 vezes, e depois diz que ainda não chegou.
 */
export function useTypicalMonths(target?: TypicalTarget) {
  return useQuery({
    queryKey: typicalMonthsKeys.of(target),
    queryFn: () => typicalMonthsApi.get(target),
    staleTime: 5 * 60_000,
    retry: false,
    refetchInterval: (q) =>
      q.state.data?.assets.some((a) => a.status === "pending") && q.state.dataUpdateCount < MAX_POLLS ? POLL_EVERY : false,
  });
}
