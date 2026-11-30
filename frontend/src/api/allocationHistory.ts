import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { request } from "./client";
import { scoped } from "./scope";
import type { AllocationHistory, AllocationPeriod } from "./allocationHistoryTypes";

export const allocationHistoryApi = {
  history: (period: AllocationPeriod) =>
    request<AllocationHistory>("GET", scoped(`/history/allocation?period=${encodeURIComponent(period)}&step=month`)),
};

export const allocationHistoryKeys = {
  all: ["allocation-history"] as const,
  history: (period: AllocationPeriod) => ["allocation-history", period] as const,
};

/**
 * A fatia de cada classe e de cada ativo no fim de cada mês. Trocar de período
 * mantém o desenho anterior até o novo chegar. As fotos são diárias: não precisa
 * de repetição.
 */
export function useAllocationHistory(period: AllocationPeriod) {
  return useQuery({
    queryKey: allocationHistoryKeys.history(period),
    queryFn: () => allocationHistoryApi.history(period),
    placeholderData: keepPreviousData,
  });
}
