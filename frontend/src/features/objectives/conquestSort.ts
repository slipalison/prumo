import type { BenchmarkObjective } from "../../api/benchmarkTypes";
import type { Objective } from "../../api/objectivesTypes";
import { objectiveName } from "../../lib/objectives";
import type { SortSpec } from "../../lib/sort";
import { achievedGoal, benchmarkName } from "./benchmarkStory";

/*
 * A ordem das Conquistas (docs/design.md, "Ordenar tabelas e listas"): as
 * conquistas de valor e as de índice numa lista só, por padrão da mais recente
 * para a mais antiga. A meta é a do valor; a conquista de índice não tem meta
 * em número e vai para o fim quando a lista ordena por ela.
 */

/** Uma conquista na lista: a de um objetivo de valor ou a de um objetivo de índice. */
export type Conquest =
  | { kind: "goal"; key: string; objective: Objective; achievedAt: string | null; name: string; target: number }
  | { kind: "index"; key: string; objective: BenchmarkObjective; achievedAt: string | null; name: string; target: null };

/** As conquistas na ordem de entrada: as de valor (da mais recente) e depois as de índice (na ordem dos índices). */
export function conquestList(goals: readonly Objective[], indexes: readonly BenchmarkObjective[]): Conquest[] {
  return [
    ...goals.map((objective): Conquest => ({
      kind: "goal",
      key: objective.id,
      objective,
      achievedAt: objective.achieved_at,
      name: objectiveName(objective),
      target: objective.target,
    })),
    ...indexes.map((objective): Conquest => ({
      kind: "index",
      key: `benchmark:${objective.id}`,
      objective,
      achievedAt: objective.achieved_at,
      name: benchmarkName(achievedGoal(objective)),
      target: null,
    })),
  ];
}

export const CONQUEST_SORT: SortSpec<Conquest> = {
  id: "objetivos.conquistas",
  defaultIs: { by: "achieved_at", dir: "desc" },
  fields: [
    { key: "achieved_at", label: "Conquistado em", kind: "date", when: "past", value: (c) => c.achievedAt },
    { key: "name", label: "Objetivo", kind: "text", value: (c) => c.name },
    { key: "target", label: "Meta", kind: "number", value: (c) => c.target },
  ],
};
