import type { SealCriterionCode, SealKind, SealLimit, SealLimitKey, SealPatch, SealSettings } from "../../api/sealTypes";
import { parseDecimal } from "../../lib/format";
import { counted, CRITERION_NAME, LIMIT_PAIRS, limitText } from "./sealText";

/*
 * Os limites do selo. O par (Atende e Atenção) é a unidade de gravação: os dois
 * não se invertem, então levar 2 e 3 para 4 e 5 só grava quando os dois
 * combinam, num pedido só.
 */

export type LimitPair = { criterion: SealCriterionCode; met: SealLimit; caution: SealLimit };

export type LimitBlock = { criterion: SealCriterionCode; name: string; pairs: LimitPair[] };

const LIMIT_ORDER: Record<SealKind, SealCriterionCode[]> = { company: ["profit", "debt", "tag_along"], fund: ["vacancy", "properties", "leverage"] };

/** Os blocos de limite de um tipo, na ordem dos critérios (o lucro tem dois pares). */
export function limitBlocks(settings: SealSettings, kind: SealKind): LimitBlock[] {
  const byKey = new Map(settings.limits.map((limit) => [limit.key, limit]));
  return LIMIT_ORDER[kind].flatMap((criterion) => {
    const pairs = LIMIT_PAIRS.filter((p) => p.criterion === criterion).flatMap((p) => {
      const met = byKey.get(p.met);
      const caution = byKey.get(p.caution);
      return met && caution ? [{ criterion, met, caution }] : [];
    });
    return pairs.length > 0 ? [{ criterion, name: CRITERION_NAME[criterion], pairs }] : [];
  });
}

/* ---------- A conta do campo ---------- */

export type Parsed = { value: number; error: null } | { value: null; error: string };

/** O que a pessoa digitou, dentro da faixa do limite; até quatro casas. */
export function parseLimit(limit: SealLimit, text: string): Parsed {
  const typed = parseDecimal(text.replace(/[×%]\s*$/, ""));
  if (typed === null) return { value: null, error: "Digite um número, ou volte ao padrão." };
  const value = Math.round(typed * 10_000) / 10_000;
  const fits = value >= limit.min && value <= limit.max && (!limit.integer || Number.isInteger(value));
  if (fits) return { value, error: null };
  return { value: null, error: `Use ${limit.integer ? "um número inteiro " : ""}de ${limitText(limit.min, null)} a ${limitText(limit.max, null)}.` };
}

const INVERTED_TAIL = "Só grava quando os dois combinam.";

/**
 * O aviso do par invertido: qual falta ajustar, e até onde. Fala do outro
 * campo, o que a pessoa ainda não mexeu.
 */
export function pairError(pair: LimitPair, met: number, caution: number, edited: "met" | "caution"): string {
  const less = pair.met.bound === "max";
  const inverted = less ? met > caution : met < caution;
  if (!inverted) return "";
  if (edited === "met") return `Falta ajustar a Atenção: ela precisa ser ${limitText(met, pair.met.unit)} ou ${less ? "mais" : "menos"}. ${INVERTED_TAIL}`;
  return `Falta ajustar o Atende: ele precisa ser ${limitText(caution, pair.met.unit)} ou ${less ? "menos" : "mais"}. ${INVERTED_TAIL}`;
}

/* ---------- O pedido ---------- */

export type LimitChange = { patch: SealPatch; undo: SealPatch; before: string };

const restored = (limit: SealLimit) => (limit.custom ? limit.value : null);

/** Os limites do critério antes da mudança ("2× e 3×"; no lucro, "10 e 10; 8 e 5"). */
export function limitsSummary(block: LimitBlock, pick: (limit: SealLimit) => number = (limit) => limit.value): string {
  const line = (role: "met" | "caution") => block.pairs.map((pair) => limitText(pick(pair[role]), pair[role].unit)).join(" e ");
  if (block.pairs.length > 1) return `${line("met")}; ${line("caution")}`;
  return `${line("met")} e ${line("caution")}`;
}

/** Grava o par: só o que mudou, os dois juntos quando os dois mudaram. `null` sem mudança. */
export function pairChange(block: LimitBlock, pair: LimitPair, met: number, caution: number): LimitChange | null {
  const changed = [
    { limit: pair.met, value: met },
    { limit: pair.caution, value: caution },
  ].filter(({ limit, value }) => value !== limit.value);
  if (changed.length === 0) return null;
  return {
    patch: { limits: limitsOf(changed.map(({ limit, value }) => [limit.key, value])) },
    undo: { limits: limitsOf(changed.map(({ limit }) => [limit.key, restored(limit)])) },
    before: limitsSummary(block),
  };
}

/** Volta ao padrão os limites mudados de um ou mais critérios. `null` quando nenhum mudou. */
export function defaultChange(blocks: readonly LimitBlock[]): LimitChange | null {
  const custom = blocks.flatMap((b) => b.pairs.flatMap((p) => [p.met, p.caution])).filter((limit) => limit.custom);
  if (custom.length === 0) return null;
  const only = blocks.length === 1 ? blocks[0] : undefined;
  return {
    patch: { limits: limitsOf(custom.map((limit) => [limit.key, null])) },
    undo: { limits: limitsOf(custom.map((limit) => [limit.key, limit.value])) },
    before: only ? limitsSummary(only) : counted(custom.length, ["limite seu", "limites seus"]),
  };
}

const limitsOf = (entries: ReadonlyArray<[SealLimitKey, number | null]>): NonNullable<SealPatch["limits"]> => Object.fromEntries(entries);

/* ---------- As três linhas ---------- */

/** O que fica fora dos dois limites, na terceira linha: "acima de 3×", "menos de 5". */
export function unmetRule(pair: LimitPair, caution: number): string {
  const text = limitText(caution, pair.caution.unit);
  return pair.met.bound === "max" ? `acima de ${text}` : `menos de ${text}`;
}

const ROLE_WORD = { met: "atende", caution: "atenção" } as const;
const UNIT_WORD: Partial<Record<SealLimit["unit"], string>> = { multiple: "em vezes", percent: "em por cento" };

/** O nome do campo para o leitor de tela ("Dívida líquida/EBITDA, atende até, em vezes"). */
export function limitLabel(limit: SealLimit): string {
  if (limit.key === "profit_met_years" || limit.key === "profit_caution_years") return `Lucro, ${ROLE_WORD[limit.role]} com lucro em quantos dos 10 exercícios`;
  if (limit.key === "listed_met_years" || limit.key === "listed_caution_years") return `Lucro, ${ROLE_WORD[limit.role]} com quantos anos em bolsa ou mais`;
  const direction = limit.bound === "max" ? "até" : "a partir de";
  return [CRITERION_NAME[limit.criterion], `${ROLE_WORD[limit.role]} ${direction}`, UNIT_WORD[limit.unit] ?? ""].filter(Boolean).join(", ");
}
