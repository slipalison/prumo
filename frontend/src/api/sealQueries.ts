import { keepPreviousData, useMutation, useQuery, useQueryClient, type QueryClient } from "@tanstack/react-query";
import { useMemo } from "react";
import { marketKeys } from "./market";
import { sealApi, SEALS_BATCH } from "./seal";
import type { Seal, SealCriterionCode, SealGradeChange, SealGradeEntry, SealLimit, SealPatch, SealSettings, SealsPage } from "./sealTypes";

export const sealKeys = {
  all: ["seal"] as const,
  settings: ["seal", "settings"] as const,
  /** Tudo o que muda quando um limite ou uma nota muda. */
  seals: ["seal", "seals"] as const,
  one: (symbol: string) => ["seal", "seals", "one", symbol] as const,
  many: (symbols: readonly string[]) => ["seal", "seals", "many", symbols.join(",")] as const,
};

const SAVE_KEY = ["seal", "save"] as const;

/** Os limites, as notas e o catálogo de setores e segmentos. */
export function useSealSettings(enabled = true) {
  return useQuery({ queryKey: sealKeys.settings, queryFn: sealApi.settings, enabled, staleTime: 5 * 60_000, retry: false });
}

/** O selo de um ativo, com os critérios (a página dele e a aba Selo). */
export function useSeal(symbol: string, enabled = true) {
  return useQuery({
    queryKey: sealKeys.one(symbol),
    queryFn: () => sealApi.one(symbol),
    enabled: enabled && symbol.length > 0,
    staleTime: 60_000,
    retry: false,
  });
}

/** Os símbolos de uma tela: maiúsculos, sem repetir e em ordem (a mesma lista é o mesmo pedido). */
export function sealSymbols(symbols: ReadonlyArray<string | null>): string[] {
  const unique = new Set(symbols.flatMap((s) => (s ? [s.trim().toUpperCase()] : [])).filter(Boolean));
  return [...unique].sort((a, b) => a.localeCompare(b));
}

async function fetchSeals(symbols: readonly string[]): Promise<SealsPage> {
  const batches = Array.from({ length: Math.ceil(symbols.length / SEALS_BATCH) }, (_, i) => symbols.slice(i * SEALS_BATCH, (i + 1) * SEALS_BATCH));
  const pages = await Promise.all(batches.map((batch) => sealApi.many(batch)));
  return { computed_at: pages[0]?.computed_at ?? null, seals: Object.assign({}, ...pages.map((page) => page.seals)) as Record<string, Seal> };
}

/** Os selos de uma lista inteira num pedido só (em lotes de 200), nunca um por linha. */
export function useSeals(symbols: ReadonlyArray<string | null>, enabled = true) {
  const list = useMemo(() => sealSymbols(symbols), [symbols]);
  return useQuery({
    queryKey: sealKeys.many(list),
    queryFn: () => fetchSeals(list),
    enabled: enabled && list.length > 0,
    staleTime: 60_000,
    retry: false,
    placeholderData: keepPreviousData,
  });
}

/* ---------- Gravar ---------- */

const sameGrade = (a: { scope: string; key: string }, b: { scope: string; key: string }) => a.scope === b.scope && a.key === b.key;

function withGrade(grades: readonly SealGradeEntry[], change: SealGradeChange): SealGradeEntry[] {
  const others = grades.filter((g) => !sameGrade(g, change));
  return change.grade ? [...others, { scope: change.scope, key: change.key, grade: change.grade }] : others;
}

function withLimit(limit: SealLimit, limits: SealPatch["limits"]): SealLimit {
  const next = limits?.[limit.key];
  if (next === undefined) return limit;
  const value = next ?? limit.default;
  return { ...limit, value, custom: value !== limit.default };
}

/** Os ajustes com a mudança por cima: o que a tela mostra enquanto o servidor responde. */
export function applySealPatch(settings: SealSettings, patch: SealPatch): SealSettings {
  return {
    ...settings,
    limits: settings.limits.map((limit) => withLimit(limit, patch.limits)),
    grades: (patch.grades ?? []).reduce((grades, change) => withGrade(grades, change), settings.grades),
  };
}

/**
 * Volta ao de antes só o que ainda está como esta gravação deixou: o toque mais
 * novo na mesma linha fica.
 */
function rollback(current: SealSettings, before: SealSettings, patch: SealPatch): SealSettings {
  const mine = applySealPatch(before, patch);
  const gradeOf = (settings: SealSettings, change: SealGradeChange) => settings.grades.find((g) => sameGrade(g, change))?.grade ?? null;
  const grades = (patch.grades ?? []).filter((change) => gradeOf(current, change) === gradeOf(mine, change));
  const limits = current.limits.map((limit) => {
    if (patch.limits?.[limit.key] === undefined) return limit;
    const sent = mine.limits.find((l) => l.key === limit.key);
    return sent?.value === limit.value ? (before.limits.find((l) => l.key === limit.key) ?? limit) : limit;
  });
  return { ...applySealPatch(current, { grades: grades.map((change) => ({ ...change, grade: gradeOf(before, change) })) }), limits };
}

/**
 * O pedido, em partes quando há mais notas do que cabem num só (o "Voltar todas
 * as ações às calculadas" de quem deu muitas): vale a resposta da última.
 */
async function changeInBatches(patch: SealPatch): Promise<SealSettings> {
  const grades = patch.grades ?? [];
  let settings = await sealApi.change(grades.length > SEALS_BATCH ? { ...patch, grades: grades.slice(0, SEALS_BATCH) } : patch);
  for (let from = SEALS_BATCH; from < grades.length; from += SEALS_BATCH) {
    settings = await sealApi.change({ grades: grades.slice(from, from + SEALS_BATCH) });
  }
  return settings;
}

/**
 * Grava uma nota ou um limite. A tela muda no toque; os pedidos saem um por vez,
 * na ordem dos toques (`scope`), e só o último a chegar escreve os ajustes do
 * servidor: a resposta de um não desfaz um toque mais novo.
 */
export function useSealSave() {
  const client = useQueryClient();
  return useMutation({
    mutationKey: SAVE_KEY,
    scope: { id: "seal-save" },
    mutationFn: changeInBatches,
    onMutate: async (patch: SealPatch) => {
      await client.cancelQueries({ queryKey: sealKeys.settings });
      const before = client.getQueryData<SealSettings>(sealKeys.settings);
      if (before) client.setQueryData<SealSettings>(sealKeys.settings, applySealPatch(before, patch));
      return { before };
    },
    onSuccess: (settings) => {
      if (client.isMutating({ mutationKey: SAVE_KEY }) === 1) client.setQueryData(sealKeys.settings, settings);
    },
    onError: (_error, patch, context) => {
      const before = context?.before;
      const current = client.getQueryData<SealSettings>(sealKeys.settings);
      if (before && current) client.setQueryData<SealSettings>(sealKeys.settings, rollback(current, before, patch));
      // Em partes, a falha pode ter vindo depois de uma já gravada: quem sabe é o servidor.
      if ((patch.grades?.length ?? 0) > SEALS_BATCH) void client.invalidateQueries({ queryKey: sealKeys.settings });
    },
  });
}

/**
 * Refaz o que depende dos limites e das notas (o selo de cada tela e as linhas
 * do Rastreador). Só o último de uma sequência de toques refaz; devolve se
 * refez.
 */
export async function refreshSeals(client: QueryClient): Promise<boolean> {
  if (client.isMutating({ mutationKey: SAVE_KEY }) > 0) return false;
  await Promise.all([client.invalidateQueries({ queryKey: sealKeys.seals }), client.invalidateQueries({ queryKey: marketKeys.screenAll })]);
  return true;
}

/** O critério de um selo pelo código. */
export function criterionOf(seal: Seal | undefined, criterion: SealCriterionCode) {
  return seal?.criteria.find((c) => c.criterion === criterion);
}
