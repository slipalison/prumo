import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { request } from "./client";
import { scoped } from "./scope";
import { whileRebuilding } from "./performance";
import type { Diversification, Risk, RiskWindow } from "./riskTypes";

export const riskApi = {
  get: (window: RiskWindow) => request<Risk>("GET", scoped(`/risk?window=${encodeURIComponent(window)}`)),
  diversification: () => request<Diversification>("GET", scoped("/risk/diversification")),
};

export const riskKeys = {
  risk: (window: RiskWindow) => ["risk", window] as const,
  diversification: ["risk", "diversification"] as const,
};

/** Trocar de janela mantém os números anteriores até os novos chegarem. */
export function useRisk(window: RiskWindow) {
  return useQuery({
    queryKey: riskKeys.risk(window),
    queryFn: () => riskApi.get(window),
    placeholderData: keepPreviousData,
    refetchInterval: (query) => whileRebuilding(query.state.data),
  });
}

/** A correlação média por janela e os pares opostos: as cinco janelas numa consulta só. */
export function useDiversification() {
  return useQuery({
    queryKey: riskKeys.diversification,
    queryFn: riskApi.diversification,
    refetchInterval: (query) => whileRebuilding(query.state.data),
  });
}
