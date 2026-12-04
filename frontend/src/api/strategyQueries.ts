import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { objectivesKeys } from "./objectives";
import { strategyApi, strategyKeys, type StrategiesQuery } from "./strategy";
import { fromServer } from "./strategyAdapter";
import type { StrategyClassShare, StrategyParams } from "./strategyTypes";

export { strategyKeys };

/**
 * Os caminhos de um objetivo, na forma da tela. Trocar o prazo ou o sob medida
 * mantém os números de antes na tela até os novos chegarem (o quadro não pisca
 * em esqueleto).
 */
export function useStrategies(objectiveId: string | null, query: StrategiesQuery) {
  return useQuery({
    queryKey: strategyKeys.list(objectiveId ?? "", query),
    queryFn: () => strategyApi.list(objectiveId ?? "", query),
    select: fromServer,
    enabled: objectiveId !== null,
    // Os números de antes só ficam na tela enquanto é o mesmo objetivo: o de outro objetivo enganaria.
    placeholderData: (previous, previousQuery) => (previousQuery?.queryKey[1] === (objectiveId ?? "") ? previous : undefined),
    retry: false,
  });
}

/**
 * O mesmo valor em cada caminho (o painel do Aportar). Só com valor; um erro
 * apenas tira o painel da tela, sem tentar de novo.
 */
export function usePathPlans(amount: number, mix: readonly StrategyClassShare[] | null) {
  return useQuery({
    queryKey: strategyKeys.paths(amount, mix),
    queryFn: () => strategyApi.paths(amount, mix),
    enabled: amount > 0,
    retry: false,
  });
}

/** Guardar ou tirar o caminho de um objetivo muda o que o Aportar traz escolhido e a marca do quadro. */
function useInvalidate() {
  const client = useQueryClient();
  return () =>
    Promise.all([
      client.invalidateQueries({ queryKey: strategyKeys.all }),
      client.invalidateQueries({ queryKey: objectivesKeys.all }),
    ]);
}

export function useChooseStrategy() {
  const invalidate = useInvalidate();
  return useMutation({
    mutationFn: ({ objectiveId, strategy }: { objectiveId: string; strategy: StrategyParams }) => strategyApi.choose(objectiveId, strategy),
    onSuccess: invalidate,
  });
}

export function useClearStrategy() {
  const invalidate = useInvalidate();
  return useMutation({ mutationFn: (objectiveId: string) => strategyApi.clear(objectiveId), onSuccess: invalidate });
}

export function useSaveDeadline() {
  const invalidate = useInvalidate();
  return useMutation({
    mutationFn: ({ objectiveId, month }: { objectiveId: string; month: string | null }) => strategyApi.saveDeadline(objectiveId, month),
    onSuccess: invalidate,
  });
}
