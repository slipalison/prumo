import { keepPreviousData, useMutation, useQuery, useQueryClient, type QueryClient } from "@tanstack/react-query";
import { useDebouncedValue } from "../lib/useDebouncedValue";
import { allocationHistoryKeys } from "./allocationHistory";
import { analysisKeys } from "./analysis";
import { cashKeys } from "./cashQueries";
import { api, type ListOrder } from "./client";
import type { StrategyChoice } from "./strategyTypes";
import type {
  Asset,
  ChecklistKind,
  ContributionRequest,
  CreateAssetRequest,
  GoalTargets,
  Portfolio,
  UpdateAssetRequest,
} from "./types";

export const keys = {
  portfolio: ["portfolio"] as const,
  contributions: ["contributions"] as const,
  info: ["info"] as const,
  me: ["me"] as const,
  symbols: (query: string) => ["symbols", query] as const,
};

function invalidatePortfolio(client: QueryClient) {
  // A análise sai da mesma carteira: mudou uma, mudou a outra.
  void client.invalidateQueries({ queryKey: analysisKeys.all });
  return client.invalidateQueries({ queryKey: keys.portfolio });
}

export function usePortfolio() {
  return useQuery({ queryKey: keys.portfolio, queryFn: api.portfolio });
}

export function useContributions() {
  return useQuery({ queryKey: keys.contributions, queryFn: api.contributions });
}

/**
 * O histórico de aportes na ordem escolhida (o servidor ordena antes de cortar
 * nos 200). A ordem vai na chave; trocar de ordem deixa a lista anterior na
 * tela até a nova chegar. A mesma raiz de `useContributions`: registrar um
 * aporte atualiza as duas.
 */
export function useContributionHistory(order: ListOrder) {
  return useQuery({
    queryKey: [...keys.contributions, order.sort, order.direction] as const,
    queryFn: () => api.contributionHistory(order),
    placeholderData: keepPreviousData,
  });
}

export function useInfo() {
  return useQuery({ queryKey: keys.info, queryFn: api.info, staleTime: Infinity, retry: false });
}

export function useMe() {
  return useQuery({ queryKey: keys.me, queryFn: api.me, staleTime: Infinity, retry: false });
}

/** O pedido do plano: o valor e, fora do balanceado sem objetivo, o caminho. */
export type PlanRequest = { amount: number; strategy?: StrategyChoice };

export function usePlan() {
  return useMutation({ mutationFn: ({ amount, strategy }: PlanRequest) => api.plan(amount, strategy) });
}

export function useContribute() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (body: ContributionRequest) => api.contribute(body),
    onSuccess: async () => {
      await Promise.all([
        invalidatePortfolio(client),
        client.invalidateQueries({ queryKey: keys.contributions }),
        // O aporte baixou o caixa que usou.
        client.invalidateQueries({ queryKey: cashKeys.all }),
      ]);
    },
  });
}

/** Metas: a carteira já mostra o alvo novo antes de o servidor responder. */
export function useSaveGoals() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (targets: GoalTargets) => api.saveGoals({ targets }),
    onMutate: async (targets) => {
      await client.cancelQueries({ queryKey: keys.portfolio });
      const previous = client.getQueryData<Portfolio>(keys.portfolio);
      if (previous) {
        client.setQueryData<Portfolio>(keys.portfolio, {
          ...previous,
          classes: previous.classes.map((c) => ({ ...c, target_percent: targets[c.asset_class] })),
        });
      }
      return { previous };
    },
    onError: (_error, _targets, context) => {
      if (context?.previous) client.setQueryData(keys.portfolio, context.previous);
    },
    onSettled: () => {
      // A meta nova entra no histórico das metas do servidor: o desenho no tempo a relê.
      void client.invalidateQueries({ queryKey: allocationHistoryKeys.all });
      return invalidatePortfolio(client);
    },
  });
}

export function useCreateAsset() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (body: CreateAssetRequest) => api.createAsset(body),
    onSuccess: () => invalidatePortfolio(client),
  });
}

export function useUpdateAsset() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: ({ id, body }: { id: string; body: UpdateAssetRequest }) => api.updateAsset(id, body),
    onSuccess: (asset: Asset) => {
      const previous = client.getQueryData<Portfolio>(keys.portfolio);
      if (previous) {
        client.setQueryData<Portfolio>(keys.portfolio, {
          ...previous,
          assets: previous.assets.map((a) => (a.id === asset.id ? asset : a)),
        });
      }
      return invalidatePortfolio(client);
    },
  });
}

export function useDeleteAsset() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => api.deleteAsset(id),
    onSuccess: () => invalidatePortfolio(client),
  });
}

export function useAddQuestion() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: ({ checklist, prompt }: { checklist: ChecklistKind; prompt: string }) =>
      api.addQuestion(checklist, prompt),
    onSuccess: () => invalidatePortfolio(client),
  });
}

export function useUpdateQuestion() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: ({ id, prompt }: { id: string; prompt: string }) => api.updateQuestion(id, prompt),
    onSuccess: () => invalidatePortfolio(client),
  });
}

export function useDeleteQuestion() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => api.deleteQuestion(id),
    onSuccess: () => invalidatePortfolio(client),
  });
}

export function useResetChecklist() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (checklist: ChecklistKind) => api.resetChecklist(checklist),
    onSuccess: () => invalidatePortfolio(client),
  });
}

export function useRefreshQuotes() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: () => api.refreshQuotes(),
    onSuccess: () => invalidatePortfolio(client),
  });
}

/** Autocompletar: espera a pessoa parar de digitar e só busca com 2+ letras. */
export function useSymbolSearch(query: string) {
  const debounced = useDebouncedValue(query.trim(), 250);
  return useQuery({
    queryKey: keys.symbols(debounced.toUpperCase()),
    queryFn: ({ signal }) => api.searchSymbols(debounced, signal),
    enabled: debounced.length >= 2,
    staleTime: 5 * 60_000,
    retry: false,
  });
}
