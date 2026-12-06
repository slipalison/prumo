import { keepPreviousData, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { benchmarkApi, benchmarkKeys } from "./benchmark";
import type { BenchmarkRequest } from "./benchmarkTypes";

export { benchmarkKeys };

/** Os objetivos de índice do alcance, com o placar. Falha aqui não derruba a tela de Objetivos: a seção só não aparece. */
export function useBenchmarkObjectives(enabled = true) {
  return useQuery({ queryKey: benchmarkKeys.list, queryFn: benchmarkApi.list, retry: false, enabled });
}

/** A folha de um objetivo de índice (com a frequência histórica), pela taxa da renda fixa pedida. */
export function useBenchmarkSheet(id: string | null, fixedRate: number | null) {
  return useQuery({
    queryKey: benchmarkKeys.sheet(id ?? "", fixedRate),
    queryFn: () => benchmarkApi.sheet(id ?? "", fixedRate),
    enabled: id !== null,
    retry: false,
    placeholderData: keepPreviousData,
  });
}

function useInvalidate() {
  const client = useQueryClient();
  return () => client.invalidateQueries({ queryKey: benchmarkKeys.all });
}

export function useCreateBenchmark() {
  const invalidate = useInvalidate();
  return useMutation({ mutationFn: (body: BenchmarkRequest) => benchmarkApi.create(body), onSuccess: invalidate });
}

export function useUpdateBenchmark() {
  const invalidate = useInvalidate();
  return useMutation({
    mutationFn: ({ id, body }: { id: string; body: Partial<BenchmarkRequest> }) => benchmarkApi.update(id, body),
    onSuccess: invalidate,
  });
}

export function useDeleteBenchmark() {
  const invalidate = useInvalidate();
  return useMutation({ mutationFn: (id: string) => benchmarkApi.remove(id), onSuccess: invalidate });
}
