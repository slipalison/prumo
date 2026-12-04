import { useQuery } from "@tanstack/react-query";
import { request } from "./client";
import { scoped } from "./scope";
import type { QuestionnaireKind, QuestionnairePreview } from "./types";

export const questionnaireKeys = {
  preview: (id: string, kind: QuestionnaireKind) => ["questionnaire-preview", id, kind] as const,
};

export const questionnaireApi = {
  /** "Ver como fica": a nota e o peso hoje e no questionário escolhido, sem gravar nada. */
  preview: (id: string, kind: QuestionnaireKind) =>
    request<QuestionnairePreview>(
      "GET",
      scoped(`/assets/${encodeURIComponent(id)}/questionnaire-preview?kind=${encodeURIComponent(kind)}`),
    ),
};

/** A prévia da troca; `kind` nulo não busca nada. */
export function useQuestionnairePreview(id: string, kind: QuestionnaireKind | null) {
  return useQuery({
    queryKey: questionnaireKeys.preview(id, kind ?? "stocks"),
    queryFn: () => questionnaireApi.preview(id, kind ?? "stocks"),
    enabled: kind !== null,
  });
}
