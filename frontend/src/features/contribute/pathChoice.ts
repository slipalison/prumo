import type { StrategyChoice, StrategyClassShare, StrategyParams } from "../../api/strategyTypes";
import type { ShareClass } from "../strategy/ClassShareChips";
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
