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
  AssistantChange,
  AssistantClient,
  AssistantsActivity,
  AssistantsSettings,
  UndoChangeResult,
} from "./assistantsTypes";

const enc = encodeURIComponent;

/**
 * A ordem de uma visão da atividade, pedida ao servidor (ordena antes do teto:
 * 100 lotes, 200 acessos, 100 mudanças). A tela manda sempre os dois, inclusive
 * na ordem padrão; sem ela, a resposta é a de sempre (a mais nova primeiro).
 */
export type ActivityOrder = { sort: string; direction: "asc" | "desc" };

function orderQuery(order: ActivityOrder | null): string {
  return order ? `&sort=${enc(order.sort)}&direction=${order.direction}` : "";
}

/** Os assistentes de IA da pessoa: sem o prefixo de carteira (docs/api.md § Assistentes de IA). */
export const assistantsApi = {
  settings: () => request<AssistantsSettings>("GET", "/settings/assistants"),
  setAccess: (enabled: boolean) => request<AssistantsSettings>("PUT", "/settings/assistants", { access_enabled: enabled }),
  setBlocked: (id: string, blocked: boolean) =>
    request<AssistantClient>("PUT", `/settings/assistants/clients/${encodeURIComponent(id)}`, { blocked }),
  activity: (period: ActivityPeriod, view: ActivityView, order: ActivityOrder | null = null) =>
    request<AssistantsActivity>("GET", `/assistants/activity?period=${period}&view=${view}${orderQuery(order)}`),
  assetChanges: (market: AnswerMarket, symbol: string) =>
    request<AssistantChange[]>("GET", `/assistants/changes?market=${market}&symbol=${enc(symbol)}`),
  undoChange: (id: string) => request<UndoChangeResult>("POST", `/assistants/changes/${enc(id)}/undo`),
};

export const assistantsKeys = {
  all: ["assistants"] as const,
  settings: ["assistants", "settings"] as const,
  activity: (period: ActivityPeriod, view: ActivityView, order: ActivityOrder | null = null) =>
    ["assistants", "activity", period, view, order?.sort ?? null, order?.direction ?? null] as const,
  assetChanges: (market: AnswerMarket, symbol: string) => ["assistants", "changes", market, symbol] as const,
};

export function useAssistants() {
  return useQuery({ queryKey: assistantsKeys.settings, queryFn: assistantsApi.settings, staleTime: 30_000, retry: false });
}

/**
 * A atividade de um período numa das três visões, na ordem pedida; trocar
 * período, visão ou ordem mantém a lista anterior até chegar a nova.
 */
export function useAssistantsActivity(period: ActivityPeriod, view: ActivityView, order: ActivityOrder | null, enabled = true) {
  return useQuery({
    queryKey: assistantsKeys.activity(period, view, order),
    queryFn: () => assistantsApi.activity(period, view, order),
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
