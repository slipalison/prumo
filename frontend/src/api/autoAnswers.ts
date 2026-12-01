import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { analysisKeys } from "./analysis";
import type { AdoptRequest, AdoptResult, AutoRuleCode, AutoRules } from "./autoAnswersTypes";
import { request } from "./client";
import { keys } from "./queries";
import { scoped } from "./scope";
import type { ChecklistQuestion } from "./types";

export const autoAnswersKeys = {
  rules: ["auto-rules"] as const,
};

export const autoAnswersApi = {
  /** As regras de cada checklist, em linguagem comum (Ajustes › Critérios). */
  rules: () => request<AutoRules>("GET", "/auto-rules"),
  /** Liga (`code`) ou tira (`null`) a regra de uma pergunta. */
  setRule: (id: string, rule: AutoRuleCode | null) =>
    request<ChecklistQuestion>("PATCH", `/checklist-questions/${encodeURIComponent(id)}`, { auto_rule: rule }),
  /** "Usar o dado" em lote: `apply: false` é só a prévia. */
  adopt: (body: AdoptRequest) => request<AdoptResult>("POST", scoped("/auto-answers/adopt"), body),
};

export function useAutoRules() {
  return useQuery({ queryKey: autoAnswersKeys.rules, queryFn: autoAnswersApi.rules, staleTime: Infinity });
}

function useRefreshPortfolio() {
  const client = useQueryClient();
  return () => {
    void client.invalidateQueries({ queryKey: analysisKeys.all });
    return client.invalidateQueries({ queryKey: keys.portfolio });
  };
}

export function useSetQuestionRule() {
  const refresh = useRefreshPortfolio();
  return useMutation({
    mutationFn: ({ id, rule }: { id: string; rule: AutoRuleCode | null }) => autoAnswersApi.setRule(id, rule),
    onSuccess: refresh,
  });
}

/** A prévia não muda nada; a confirmação apaga as respostas e a carteira é relida. */
export function useAdoptAutoAnswers() {
  const refresh = useRefreshPortfolio();
  return useMutation({
    mutationFn: (body: AdoptRequest) => autoAnswersApi.adopt(body),
    onSuccess: (result) => (result.applied ? refresh() : undefined),
  });
}
