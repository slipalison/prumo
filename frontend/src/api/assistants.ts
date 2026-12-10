import { keepPreviousData, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { analysisKeys } from "./analysis";
import { ceilingKeys } from "./ceiling";
import { request } from "./client";
import { priceReferencesKeys } from "./priceReferences";
import { keys } from "./queries";
import { strategyKeys } from "./strategy";
import { studyListKeys } from "./studyList";
import type { AnswerMarket } from "./answersTypes";
import type {
  ActivityPeriod,
  ActivityView,
  AssetChanges,
  AssistantChange,
  AssistantClient,
  AssistantsActivity,
  AssistantsSettings,
  UndoChangeResult,
} from "./assistantsTypes";

const enc = encodeURIComponent;

/** A lista de mudanças de um ativo: o contrato a traz em `{ changes }`; uma lista solta também serve. */
function changesOf(body: AssetChanges | AssistantChange[]): AssistantChange[] {
  return Array.isArray(body) ? body : body.changes;
}

/** Os assistentes de IA da pessoa: sem o prefixo de carteira (docs/api.md § Assistentes de IA). */
export const assistantsApi = {
  settings: () => request<AssistantsSettings>("GET", "/settings/assistants"),
  setAccess: (enabled: boolean) => request<AssistantsSettings>("PUT", "/settings/assistants", { access_enabled: enabled }),
  setBlocked: (id: string, blocked: boolean) =>
    request<AssistantClient>("PUT", `/settings/assistants/clients/${encodeURIComponent(id)}`, { blocked }),
  activity: (period: ActivityPeriod, view: ActivityView) =>
    request<AssistantsActivity>("GET", `/assistants/activity?period=${period}&view=${view}`),
  assetChanges: async (market: AnswerMarket, symbol: string) =>
    changesOf(await request<AssetChanges | AssistantChange[]>("GET", `/assistants/changes?market=${market}&symbol=${enc(symbol)}`)),
  undoChange: (id: string) => request<UndoChangeResult>("POST", `/assistants/changes/${enc(id)}/undo`),
};

export const assistantsKeys = {
  all: ["assistants"] as const,
  settings: ["assistants", "settings"] as const,
  activity: (period: ActivityPeriod, view: ActivityView) => ["assistants", "activity", period, view] as const,
  assetChanges: (market: AnswerMarket, symbol: string) => ["assistants", "changes", market, symbol] as const,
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

/**
 * O que o assistente mudou num ativo (a faixa da Página do ativo e o rastro do
 * teto, na mesma chave: um pedido só). Falhar não tira nada da página.
 */
export function useAssetChanges(market: AnswerMarket, symbol: string) {
  return useQuery({
    queryKey: assistantsKeys.assetChanges(market, symbol),
    queryFn: () => assistantsApi.assetChanges(market, symbol),
    enabled: symbol.length > 0,
    staleTime: 30_000,
    retry: false,
  });
}

/**
 * Desfazer uma mudança do assistente pela tela. Desfazer mexe em quase tudo do
 * ativo: seguidos e a página (debaixo de `["market"]`), a lista de estudo, as
 * referências e o teto, a carteira, a Análise e a cesta. A mutação só termina
 * com a tela já relida, para a linha não mostrar o Desfazer de novo entre a
 * resposta e a leitura.
 */
export function useUndoChange() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => assistantsApi.undoChange(id),
    onSuccess: () =>
      Promise.all(
        [assistantsKeys.all, ["market"], studyListKeys.all, priceReferencesKeys.all, ceilingKeys.all, keys.portfolio, analysisKeys.all, strategyKeys.all].map((queryKey) =>
          client.invalidateQueries({ queryKey }),
        ),
      ),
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
