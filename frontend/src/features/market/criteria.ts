import type { Criteria, Indicator, SortField, Universe } from "../../api/marketTypes";
import { parseDecimal } from "../../lib/format";
import { fromCriterion, INDICATOR, SCREEN_INDICATORS, toCriterion } from "./marketText";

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
  /** Os níveis do Selo Prumo marcados (vazio não filtra). */
  seals: string[];
  excludeRecovery: boolean;
  /** Seus critérios: aderência mínima e cobertura mínima, em % (texto, como nos campos). */
  adherenceMin: string;
  coverageMin: string;
  sort: Sort;
  direction: "asc" | "desc";
};

export const EMPTY: Choice = {
  drafts: {},
  includeMissing: [],
  sectors: [],
  segments: [],
  seals: [],
  excludeRecovery: false,
  adherenceMin: "",
  coverageMin: "",
  sort: "symbol",
  direction: "asc",
};

/** Um percentual de 0 a 100 digitado, ou `null` (vazio ou fora da faixa não filtra). */
function percentOf(text: string): number | null {
  const value = parseDecimal(text);
  return value === null || value < 0 || value > 100 ? null : value;
}

export const UNIVERSES = ["stocks", "funds"] as const;

/** O número digitado como a pessoa escreve (vírgula decimal). */
function typed(value: number): string {
  return String(value).replace(".", ",");
}

/** Os critérios que vão ao servidor, a partir do que está nos campos. */
export function criteriaOf(universe: Universe, choice: Choice): Criteria {
  const ranges: Criteria["ranges"] = {};
  for (const indicator of SCREEN_INDICATORS[universe]) {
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
  const applies = (indicator: Indicator) => SCREEN_INDICATORS[universe].includes(indicator);
  return {
    universe,
    ranges,
    include_missing: choice.includeMissing.filter(applies),
    sectors: choice.sectors,
    segments: choice.segments,
    ...(choice.seals.length > 0 ? { seals: choice.seals } : {}),
    exclude_judicial_recovery: universe === "stocks" && choice.excludeRecovery,
    adherence_min: percentOf(choice.adherenceMin),
    coverage_min: percentOf(choice.coverageMin),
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
    seals: criteria.seals ?? [],
    excludeRecovery: Boolean(criteria.exclude_judicial_recovery),
    adherenceMin: criteria.adherence_min === undefined || criteria.adherence_min === null ? "" : typed(criteria.adherence_min),
    coverageMin: criteria.coverage_min === undefined || criteria.coverage_min === null ? "" : typed(criteria.coverage_min),
    sort: criteria.sort ?? "symbol",
    direction: criteria.direction ?? "asc",
  };
}
