import { request } from "./client";
import type { Objective } from "./objectivesTypes";
import { scoped } from "./scope";
import type { ServerGoalEffect, ServerStrategies } from "./strategyServer";
import type { StoredStrategy, StrategyClassShare, StrategyParams } from "./strategyTypes";

/**
 * O que muda a conta dos caminhos: o prazo "só para ver", o sob medida montado
 * na tela e as classes da cesta (sem elas, o servidor usa as que servem ao
 * objetivo).
 */
export type StrategiesQuery = { deadline: string | null; mix: StrategyClassShare[] | null; basket?: StrategyClassShare[] | null };

/** `br_reits:60,br_stocks:40`: o sob medida na consulta, na ordem em que foi montado. */
export function mixParam(mix: readonly StrategyClassShare[]): string {
  return mix.map((part) => `${part.asset_class}:${part.share}`).join(",");
}

function strategiesPath(objectiveId: string, query: StrategiesQuery): string {
  const params = new URLSearchParams();
  if (query.deadline) params.set("deadline", query.deadline);
  if (query.mix && query.mix.length > 0) params.set("mix", mixParam(query.mix));
  if (query.basket && query.basket.length > 0) params.set("basket", mixParam(query.basket));
  const search = params.toString();
  const suffix = search ? `?${search}` : "";
  return scoped(`/objectives/${encodeURIComponent(objectiveId)}/strategies${suffix}`);
}

/** Um caminho no `POST /plans/paths`: o plano de sempre por aquela estratégia, só o efeito na meta. */
export type PathPlan = { strategy: StoredStrategy; custom: boolean; goal_effect: ServerGoalEffect };

/** `POST /plans/paths`: o mesmo valor em cada caminho, na ordem fixa do quadro de Estratégias. */
export type PathPlans = { amount: number; paths: PathPlan[] };

/**
 * As chaves do cache. O plano e os objetivos mudam a conta: quem registra um
 * aporte ou troca uma premissa invalida `strategyKeys.all`.
 */
export const strategyKeys = {
  all: ["strategies"] as const,
  list: (objectiveId: string, query: StrategiesQuery) => ["strategies", objectiveId, query] as const,
  // Debaixo de `all`: registrar um aporte refaz também o painel do Aportar.
  paths: (amount: number, mix: readonly StrategyClassShare[] | null) => ["strategies", "paths", amount, mix] as const,
};

export const strategyApi = {
  /** A resposta crua do servidor; a tela lê a forma de `fromServer` (`strategyAdapter.ts`). */
  list: (objectiveId: string, query: StrategiesQuery) => request<ServerStrategies>("GET", strategiesPath(objectiveId, query)),
  choose: (objectiveId: string, strategy: StrategyParams) =>
    request<StoredStrategy>("PUT", scoped(`/objectives/${encodeURIComponent(objectiveId)}/strategy`), strategy),
  clear: (objectiveId: string) => request<undefined>("DELETE", scoped(`/objectives/${encodeURIComponent(objectiveId)}/strategy`)),
  /** Sem `mix`, só o balanceado e um direcionado por classe; com ele, o sob medida no fim. */
  paths: (amount: number, mix: readonly StrategyClassShare[] | null) =>
    request<PathPlans>("POST", scoped("/plans/paths"), mix && mix.length > 0 ? { amount, mix } : { amount }),
  /** O prazo do objetivo (`target_date`, frente B): `null` tira o prazo. */
  saveDeadline: (objectiveId: string, month: string | null) =>
    request<Objective>("PATCH", scoped(`/objectives/${encodeURIComponent(objectiveId)}`), { target_date: month }),
};
