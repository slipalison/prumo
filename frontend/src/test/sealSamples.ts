import type { SealCriterion, SealCriterionCode, SealState } from "../api/sealTypes";
import { CRITERIA_OF, fakeSeal } from "./sealFake";

/** Os sete critérios do selo (o segmento é o mesmo nos dois tipos). */
export const ALL_CRITERIA: readonly SealCriterionCode[] = [...new Set([...CRITERIA_OF.company, ...CRITERIA_OF.fund])];

/** Um critério INVENTADO de um papel do banco falso, com o que o teste quer mudar. */
export function criterionOf(symbol: string, code: SealCriterionCode, over: Partial<SealCriterion> = {}): SealCriterion {
  const found = fakeSeal(symbol).criteria.find((c) => c.criterion === code);
  if (!found) throw new Error(`${symbol} não tem o critério ${code}`);
  return { ...found, ...over };
}

/** Um critério só com estado e motivo (o que as frases do nível leem). */
export function bare(criterion: SealCriterionCode, state: SealState, over: Partial<SealCriterion> = {}): SealCriterion {
  return { criterion, state, reason: null, value: null, unit: null, limits: null, facts: [], period: null, source: null, note: null, ...over };
}
