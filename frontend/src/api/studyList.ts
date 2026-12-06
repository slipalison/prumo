import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { request } from "./client";
import type { StudyAdded, StudyClass, StudyList } from "./studyListTypes";

/** A lista de estudo dos EUA: da pessoa, sem o prefixo de carteira (docs/api.md § Lista de estudo). */
export const studyListApi = {
  list: () => request<StudyList>("GET", "/study-list"),
  add: (symbol: string, assetClass: StudyClass) => request<StudyAdded>("POST", "/study-list", { symbol, asset_class: assetClass }),
  remove: (symbol: string) => request<undefined>("DELETE", `/study-list/${encodeURIComponent(symbol)}`),
};

export const studyListKeys = { all: ["study-list"] as const };

/** A lista com o estado da leitura: as tarefas leem na volta seguinte, então confere de minuto em minuto. */
export function useStudyList() {
  return useQuery({
    queryKey: studyListKeys.all,
    queryFn: studyListApi.list,
    staleTime: 30_000,
    refetchInterval: 60_000,
    retry: false,
  });
}

/** Pôr na lista (ou trocar a classe de quem já está). Cheia: `study_list_full`. */
export function useStudyListAdd() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: ({ symbol, assetClass }: { symbol: string; assetClass: StudyClass }) => studyListApi.add(symbol, assetClass),
    onSuccess: () => client.invalidateQueries({ queryKey: studyListKeys.all }),
  });
}

/** Tirar da lista: o que é de carteira fica. */
export function useStudyListRemove() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (symbol: string) => studyListApi.remove(symbol),
    onSuccess: () => client.invalidateQueries({ queryKey: studyListKeys.all }),
  });
}
