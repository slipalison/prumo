import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { analysisKeys } from "./analysis";
import { agendaKeys } from "./agenda";
import { request } from "./client";
import { incomeKeys } from "./incomeQueries";
import { keys } from "./queries";
import { scoped } from "./scope";
import type { Asset } from "./types";
import type { AssetTreasury, CreateTreasuryRequest, TreasuryLookup } from "./usTreasuryTypes";

export const usTreasuryApi = {
  lookup: (cusip: string) => request<TreasuryLookup>("GET", `/us-treasuries/${encodeURIComponent(cusip)}`),
  ofAsset: (id: string) => request<AssetTreasury>("GET", scoped(`/assets/${encodeURIComponent(id)}/us-treasury`)),
  create: (body: CreateTreasuryRequest) => request<Asset>("POST", scoped("/us-treasuries"), body),
};

export const usTreasuryKeys = {
  lookup: (cusip: string) => ["us-treasury", "lookup", cusip] as const,
  asset: (id: string) => ["us-treasury", "asset", id] as const,
};

/** A prévia do cadastro: o título do CUSIP (só com o dígito verificador certo). */
export function useTreasuryLookup(cusip: string | null) {
  return useQuery({
    queryKey: usTreasuryKeys.lookup(cusip ?? ""),
    queryFn: () => usTreasuryApi.lookup(cusip ?? ""),
    enabled: cusip !== null,
    staleTime: 10 * 60_000,
    retry: false,
  });
}

/** O bloco do título na folha do ativo. A curva muda uma vez por dia. */
export function useAssetTreasury(id: string) {
  return useQuery({
    queryKey: usTreasuryKeys.asset(id),
    queryFn: () => usTreasuryApi.ofAsset(id),
    staleTime: 5 * 60_000,
    retry: false,
  });
}

/** O cadastro com a compra: a carteira, a Renda (os cupons) e a Agenda mudam. */
export function useCreateTreasury() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (body: CreateTreasuryRequest) => usTreasuryApi.create(body),
    onSuccess: () => {
      void client.invalidateQueries({ queryKey: analysisKeys.all });
      void client.invalidateQueries({ queryKey: incomeKeys.all });
      void client.invalidateQueries({ queryKey: agendaKeys.all });
      return client.invalidateQueries({ queryKey: keys.portfolio });
    },
  });
}
