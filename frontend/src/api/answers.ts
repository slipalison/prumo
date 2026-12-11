import { useMutation, useQuery, useQueryClient, type QueryClient } from "@tanstack/react-query";
import { analysisKeys } from "./analysis";
import { request } from "./client";
import { keys } from "./queries";
import { strategyKeys } from "./strategy";
import { studyListKeys } from "./studyList";
import type { AnswerEvents, AnswersCleared, AnswersTarget, AnswersUndone, AnswerWrite, AssetAnswers, UndoTarget } from "./answersTypes";

/*
 * As respostas do questionário pelo símbolo (docs/api.md § Respostas do
 * questionário): rotas da pessoa, sem o prefixo de carteira. A leitura serve a
 * qualquer ativo (fora ou dentro da carteira); a escrita, só fora dela (na
 * carteira a resposta vai pela aba Nota, e o servidor responde
 * `409 asset_in_portfolio`). O Desfazer vale para os dois lados.
 */

const enc = encodeURIComponent;

/** O começo do caminho: B3 em `/market/assets/{s}`, EUA em `/market/us/{s}`. */
function base({ symbol, market }: AnswersTarget): string {
  return market === "us" ? `/market/us/${enc(symbol)}/answers` : `/market/assets/${enc(symbol)}/answers`;
}

/** A classe dos EUA vai na consulta (`?class=`); a guardada na lista de estudo vence no servidor. */
function classQuery({ market, usClass }: AnswersTarget): string {
  return market === "us" && usClass ? `?class=${usClass}` : "";
}

/** O histórico por data: a única chave é a data, então basta o sentido (`?direction=`). */
function eventsQuery(target: AnswersTarget, direction: "asc" | "desc"): string {
  const usClass = classQuery(target);
  return usClass ? `${usClass}&direction=${direction}` : `?direction=${direction}`;
}

export const answersApi = {
  get: (target: AnswersTarget) => request<AssetAnswers>("GET", `${base(target)}${classQuery(target)}`),
  put: (target: AnswersTarget, questionId: string, answer: boolean | null) =>
    request<AnswerWrite>("PUT", `${base(target)}/${enc(questionId)}${classQuery(target)}`, { answer }),
  clear: (target: AnswersTarget) => request<AnswersCleared>("POST", `${base(target)}/clear${classQuery(target)}`),
  events: (target: AnswersTarget, direction: "asc" | "desc") =>
    request<AnswerEvents>("GET", `${base(target)}/events${eventsQuery(target, direction)}`),
  undo: (what: UndoTarget) => request<AnswersUndone>("POST", "/market/answers/undo", what),
};

export const answersKeys = {
  /** Debaixo de `["market"]`: seguir, deixar de seguir e responder refazem a página inteira do ativo. */
  all: ["market", "answers"] as const,
  asset: ({ symbol, market, usClass }: AnswersTarget) => ["market", "answers", market, symbol, usClass ?? null] as const,
  /** Debaixo da chave do ativo: responder e desfazer refazem o questionário e o histórico juntos. */
  events: (target: AnswersTarget, direction: "asc" | "desc") => [...answersKeys.asset(target), "events", direction] as const,
};

/** O questionário de um ativo, com a resposta de cada pergunta, a origem e o histórico. */
export function useAssetAnswers(target: AnswersTarget, enabled = true) {
  return useQuery({
    queryKey: answersKeys.asset(target),
    queryFn: () => answersApi.get(target),
    enabled: enabled && target.symbol.length > 0,
    staleTime: 30_000,
    retry: false,
  });
}

/**
 * O histórico das respostas de um ativo, por data, no sentido pedido (ordena
 * no servidor antes do teto de 200). No sentido padrão o `events` que vem com
 * o questionário já é essa lista (do mais novo, com o mesmo teto e o mesmo
 * total): quem usa liga a consulta só no outro sentido (`enabled`). A chave
 * fica sob a do ativo, então responder ou desfazer a refaz.
 */
export function useAnswerEvents(target: AnswersTarget, direction: "asc" | "desc", enabled = true) {
  return useQuery({
    queryKey: answersKeys.events(target, direction),
    queryFn: () => answersApi.events(target, direction),
    enabled: enabled && target.symbol.length > 0,
    staleTime: 30_000,
    retry: false,
  });
}

/**
 * O que muda quando uma resposta muda: a página do ativo (seguido agora, o
 * andamento em Seguidos, a régua), a lista de estudo, a cesta e, quando o
 * Desfazer mexe numa resposta de carteira, a nota da carteira e a Análise.
 */
function refreshAfterAnswer(client: QueryClient, portfolio: boolean): Promise<unknown> {
  const pending: Promise<unknown>[] = [
    client.invalidateQueries({ queryKey: ["market"] }),
    client.invalidateQueries({ queryKey: studyListKeys.all }),
    client.invalidateQueries({ queryKey: strategyKeys.all }),
  ];
  if (portfolio) {
    pending.push(
      client.invalidateQueries({ queryKey: keys.portfolio }),
      client.invalidateQueries({ queryKey: analysisKeys.all }),
      // A atividade de Ajustes › Assistentes de IA mostra o lote desfeito.
      client.invalidateQueries({ queryKey: ["assistants"] }),
    );
  }
  return Promise.all(pending);
}

/**
 * Responder uma pergunta (Sim, Não ou limpar): grava no toque. A mutação só
 * termina quando a página já tem o dado novo, para a pílula não voltar à
 * resposta antiga entre a gravação e a leitura.
 */
export function useAnswerQuestion(target: AnswersTarget) {
  const client = useQueryClient();
  return useMutation({
    mutationFn: ({ questionId, answer }: { questionId: string; answer: boolean | null }) => answersApi.put(target, questionId, answer),
    onSuccess: () => refreshAfterAnswer(client, false),
  });
}

/** Limpar todas as respostas de estudo do ativo, num lote que se desfaz como os outros. */
export function useClearAnswers(target: AnswersTarget) {
  const client = useQueryClient();
  return useMutation({
    mutationFn: () => answersApi.clear(target),
    onSuccess: () => refreshAfterAnswer(client, false),
  });
}

/** Desfazer uma mudança ou um lote (desfazer um lote de "desfeito" é o Refazer). */
export function useUndoAnswers() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (what: UndoTarget) => answersApi.undo(what),
    onSuccess: () => refreshAfterAnswer(client, true),
  });
}
