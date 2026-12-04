import type { StrategyChoice, StrategyParams } from "../../api/strategyTypes";
import { sharesProblem } from "../strategy/strategyStory";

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
  return path.params.kind === "directed" ? sharesProblem(path.params.classes, "aportar") : null;
}
