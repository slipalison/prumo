import { keepPreviousData, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { request } from "./client";
import type { ActivityPeriod, ActivityView, AssistantClient, AssistantsActivity, AssistantsSettings } from "./assistantsTypes";

/** Os assistentes de IA da pessoa: sem o prefixo de carteira (docs/api.md § Assistentes de IA). */
export const assistantsApi = {
  settings: () => request<AssistantsSettings>("GET", "/settings/assistants"),
  setAccess: (enabled: boolean) => request<AssistantsSettings>("PUT", "/settings/assistants", { access_enabled: enabled }),
  setBlocked: (id: string, blocked: boolean) =>
    request<AssistantClient>("PUT", `/settings/assistants/clients/${encodeURIComponent(id)}`, { blocked }),
  activity: (period: ActivityPeriod, view: ActivityView) =>
    request<AssistantsActivity>("GET", `/assistants/activity?period=${period}&view=${view}`),
};

export const assistantsKeys = {
  all: ["assistants"] as const,
  settings: ["assistants", "settings"] as const,
  activity: (period: ActivityPeriod, view: ActivityView) => ["assistants", "activity", period, view] as const,
};

export function useAssistants() {
  return useQuery({ queryKey: assistantsKeys.settings, queryFn: assistantsApi.settings, staleTime: 30_000, retry: false });
}

/** A atividade de um período numa das duas visões; trocar mantém a lista anterior até chegar a nova. */
export function useAssistantsActivity(period: ActivityPeriod, view: ActivityView, enabled = true) {
  return useQuery({
    queryKey: assistantsKeys.activity(period, view),
    queryFn: () => assistantsApi.activity(period, view),
    enabled,
    staleTime: 30_000,
    retry: false,
    placeholderData: keepPreviousData,
  });
}

/** Ligar ou desligar o acesso: a resposta já é o estado novo. */
export function useSetAssistantsAccess() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (enabled: boolean) => assistantsApi.setAccess(enabled),
    onSuccess: (settings) => {
      client.setQueryData(assistantsKeys.settings, settings);
      return client.invalidateQueries({ queryKey: assistantsKeys.all });
    },
  });
}

/** Bloquear ou desbloquear um assistente. */
export function useSetAssistantBlocked() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: ({ id, blocked }: { id: string; blocked: boolean }) => assistantsApi.setBlocked(id, blocked),
    onSuccess: () => client.invalidateQueries({ queryKey: assistantsKeys.settings }),
  });
}
