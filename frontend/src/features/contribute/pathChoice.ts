import type { Objective } from "../../api/objectivesTypes";
import { mixParam } from "../../api/strategy";
import { paramsOf, type StrategyChoice, type StrategyClassShare, type StrategyParams } from "../../api/strategyTypes";
import type { ShareClass } from "../strategy/ClassShareChips";
import { parseShares } from "../strategy/rulerStory";
import { defaultShares, sharesProblem } from "../strategy/strategyStory";

/** O que o Aportar pede junto com o valor: o caminho e o objetivo do aporte. */
export type PathChoice = { params: StrategyParams; objectiveId: string | null };

/**
 * O caminho no pedido do plano. O balanceado sem objetivo não manda o campo:
 * o corpo de sempre segue byte a byte (proposta § 5.3).
 */
export function choiceOf(path: PathChoice): StrategyChoice | undefined {
  if (path.params.kind === "balanced" && !path.objectiveId) return undefined;
  return { ...path.params, ...(path.objectiveId ? { objective_id: path.objectiveId } : {}) };
}

/** O que impede calcular pelo caminho (classes sem soma de 100%, nenhuma classe); `null` quando dá. */
export function pathProblemOf(path: PathChoice): string | null {
  return path.params.kind === "balanced" ? null : sharesProblem(path.params.classes, "aportar");
}

/**
 * O caminho ao trocar de opção: as classes escolhidas seguem de um para o
 * outro; a cesta fica só com as que têm régua (sem nenhuma, todas as que têm,
 * pela meta).
 */
export function paramsFor(kind: StrategyParams["kind"], shares: StrategyClassShare[], measured: readonly ShareClass[]): StrategyParams {
  if (kind === "balanced") return { kind: "balanced" };
  if (kind === "directed") return { kind: "directed", classes: shares };
  const allowed = new Set(measured.map((c) => c.asset_class));
  const kept = shares.filter((s) => allowed.has(s.asset_class));
  const picked = measured.filter((c) => kept.some((s) => s.asset_class === c.asset_class));
  return { kind: "basket", classes: defaultShares(picked.length > 0 ? picked : measured) };
}

/*
 * O endereço do Aportar com o caminho escolhido (revisão do designer, I3):
 * `#/aportar?objetivo=<id>&caminho=<balanced|directed|basket>&cesta=<classes>`.
 * `cesta` leva as classes do caminho no formato de `mixParam`
 * (`br_stocks:60,br_reits:40`), no direcionado e na cesta. Quem vem de
 * Estratégias abre o Aportar com o objetivo e o caminho já escolhidos.
 */

/** O nome de cada caminho no endereço. */
const KINDS: readonly StrategyParams["kind"][] = ["balanced", "directed", "basket"];

/** O endereço do Aportar que abre com este objetivo e este caminho. */
export function aportarHref(choice: PathChoice): string {
  const query = new URLSearchParams();
  if (choice.objectiveId) query.set("objetivo", choice.objectiveId);
  query.set("caminho", choice.params.kind);
  if (choice.params.kind !== "balanced" && choice.params.classes.length > 0) query.set("cesta", mixParam(choice.params.classes));
  return `#/aportar?${query.toString()}`;
}

/** As classes de `cesta` que servem ao caminho: na cesta, só as que têm régua; `null` sem nenhuma. */
function usableShares(kind: "directed" | "basket", shares: StrategyClassShare[] | null, measured: readonly ShareClass[]): StrategyClassShare[] | null {
  if (!shares || kind === "directed") return shares;
  const kept = shares.filter((s) => measured.some((c) => c.asset_class === s.asset_class));
  return kept.length > 0 ? kept : null;
}

/** O caminho do endereço, com as classes de `cesta`; sem classes, as guardadas no objetivo (se do mesmo tipo) ou o padrão. */
function addressParams(kind: StrategyParams["kind"], shares: StrategyClassShare[] | null, saved: StrategyParams | null, measured: readonly ShareClass[]): StrategyParams {
  if (kind === "balanced") return { kind: "balanced" };
  const classes = usableShares(kind, shares, measured) ?? (saved?.kind === kind ? saved.classes : null);
  if (classes) return { kind, classes };
  return paramsFor(kind, [], measured);
}

/**
 * O que o endereço pede, ou `null` quando ele não pede nada (o Aportar segue o
 * padrão: o último objetivo deste navegador). Objetivo que não está em
 * andamento cai no padrão inteiro: o link envelheceu. Sem `caminho`, o
 * objetivo traz o caminho guardado em Estratégias, como no seletor.
 */
export function choiceFromAddress(query: URLSearchParams, objectives: readonly Objective[], measured: readonly ShareClass[]): PathChoice | null {
  const id = query.get("objetivo");
  const kind = KINDS.find((k) => k === query.get("caminho")) ?? null;
  if (!id && !kind) return null;
  const objective = id ? objectives.find((o) => o.id === id) : null;
  if (objective === undefined) return null;
  const saved = paramsOf(objective?.strategy);
  const objectiveId = objective?.id ?? null;
  if (!kind) return saved ? { objectiveId, params: saved } : { objectiveId, params: { kind: "balanced" } };
  return { objectiveId, params: addressParams(kind, parseShares(query.get("cesta")), saved, measured) };
}
