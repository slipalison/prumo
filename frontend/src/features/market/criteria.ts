import type { Criteria, Indicator, SortField, Universe } from "../../api/marketTypes";
import { parseDecimal } from "../../lib/format";
import { fromCriterion, INDICATOR, INDICATORS, toCriterion } from "./marketText";

/*
 * Os critérios do rastreador: o que está nos campos (texto, com vírgula) e o
 * que vai ao servidor (frações, docs/api.md § Mercado), nos dois sentidos.
 */

export type Sort = Indicator | SortField;
export type Drafts = Partial<Record<Indicator, { min: string; max: string }>>;

/** O que a pessoa escolheu, em texto (os campos) e em listas. */
export type Choice = {
  drafts: Drafts;
  includeMissing: Indicator[];
  sectors: string[];
  segments: string[];
  excludeRecovery: boolean;
  sort: Sort;
  direction: "asc" | "desc";
};

export const EMPTY: Choice = { drafts: {}, includeMissing: [], sectors: [], segments: [], excludeRecovery: false, sort: "symbol", direction: "asc" };

export const UNIVERSES = ["stocks", "funds"] as const;

/** O número digitado como a pessoa escreve (vírgula decimal). */
function typed(value: number): string {
  return String(value).replace(".", ",");
}

/** Os critérios que vão ao servidor, a partir do que está nos campos. */
export function criteriaOf(universe: Universe, choice: Choice): Criteria {
  const ranges: Criteria["ranges"] = {};
  for (const indicator of INDICATORS[universe]) {
    const draft = choice.drafts[indicator];
    if (!draft) continue;
    const min = parseDecimal(draft.min);
    const max = parseDecimal(draft.max);
    if (min === null && max === null) continue;
    ranges[indicator] = {
      ...(min === null ? {} : { min: toCriterion(indicator, min) }),
      ...(max === null ? {} : { max: toCriterion(indicator, max) }),
    };
  }
  const applies = (indicator: Indicator) => INDICATORS[universe].includes(indicator);
  return {
    universe,
    ranges,
    include_missing: choice.includeMissing.filter(applies),
    sectors: choice.sectors,
    segments: choice.segments,
    exclude_judicial_recovery: universe === "stocks" && choice.excludeRecovery,
    sort: choice.sort,
    direction: choice.direction,
  };
}

/** Os campos a partir de um filtro guardado. */
export function choiceOf(criteria: Criteria): Choice {
  const drafts: Drafts = {};
  for (const [key, range] of Object.entries(criteria.ranges ?? {})) {
    const indicator = key as Indicator;
    if (!range || !(indicator in INDICATOR)) continue;
    drafts[indicator] = {
      min: range.min === undefined || range.min === null ? "" : typed(fromCriterion(indicator, range.min)),
      max: range.max === undefined || range.max === null ? "" : typed(fromCriterion(indicator, range.max)),
    };
  }
  return {
    drafts,
    includeMissing: criteria.include_missing ?? [],
    sectors: criteria.sectors ?? [],
    segments: criteria.segments ?? [],
    excludeRecovery: Boolean(criteria.exclude_judicial_recovery),
    sort: criteria.sort ?? "symbol",
    direction: criteria.direction ?? "asc",
  };
}
