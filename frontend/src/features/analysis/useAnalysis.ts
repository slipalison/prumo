import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { analysisApi, analysisKeys } from "../../api/analysis";
import type { ConfigRequest } from "../../api/analysisTypes";
import { priceReferencesKeys } from "../../api/priceReferences";

/** A análise de agora. A carteira muda a cada aporte, então nunca fica "fresca". */
export function useAnalysis() {
  return useQuery({ queryKey: analysisKeys.all, queryFn: analysisApi.analysis, retry: false });
}

/** As regras da pessoa (ligadas, limites e o rendimento-alvo do Bazin). */
export function useAnalysisConfig() {
  return useQuery({ queryKey: analysisKeys.config, queryFn: analysisApi.config, retry: false });
}

export function useSaveAnalysisConfig() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (body: ConfigRequest) => analysisApi.saveConfig(body),
    // A chave da configuração mora debaixo da da análise: uma invalidação refaz as duas. O
    // rendimento-alvo muda também as referências da Página do ativo.
    onSuccess: () =>
      Promise.all([client.invalidateQueries({ queryKey: analysisKeys.all }), client.invalidateQueries({ queryKey: priceReferencesKeys.all })]),
  });
}
