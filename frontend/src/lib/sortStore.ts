import type { SortOrder, SortState } from "./sort";
import { VIEW_CHOICE_PREFIX } from "./viewChoice";

/*
 * A ordem lembrada de cada tabela, neste aparelho (docs/design.md, "Ordenar
 * tabelas e listas › Lembrar"): `prumo.sort.v1.<id>` = `{"by":"value","dir":"desc"}`.
 * Na ordem padrão a chave não existe. Com o localStorage bloqueado (aba
 * privada estrita), a ordem vale na sessão, guardada aqui na memória.
 *
 * Quem lê é o `useSort`, por `useSyncExternalStore`: duas tabelas com o mesmo
 * `id` na mesma tela (a mesma tabela em dois lugares) mudam juntas.
 */

/** Prefixo das ordens lembradas; `v1` é a versão do formato do valor. */
export const SORT_PREFIX = "prumo.sort.v1.";

const memory = new Map<string, string | null>();
const listeners = new Map<string, Set<() => void>>();

function storageKey(id: string): string {
  return SORT_PREFIX + id;
}

/** O texto guardado, como está (para o `useSyncExternalStore`: texto compara por valor). */
export function readRawSort(id: string): string | null {
  const key = storageKey(id);
  if (memory.has(key)) return memory.get(key) ?? null;
  try {
    return window.localStorage.getItem(key);
  } catch {
    return null;
  }
}

function writeRaw(key: string, value: string | null): void {
  try {
    if (value === null) window.localStorage.removeItem(key);
    else window.localStorage.setItem(key, value);
    memory.delete(key);
  } catch {
    // Armazenamento bloqueado: a ordem vale até recarregar.
    memory.set(key, value);
  }
}

function notify(id: string): void {
  for (const listener of listeners.get(id) ?? []) listener();
}

/** O que está guardado: a ordem, `null` (nada), ou `"corrupt"` (JSON inválido ou sentido desconhecido). */
export function parseStoredSort(raw: string | null): SortOrder | null | "corrupt" {
  if (raw === null) return null;
  try {
    const value: unknown = JSON.parse(raw);
    if (typeof value !== "object" || value === null) return "corrupt";
    const { by, dir } = value as { by?: unknown; dir?: unknown };
    if (typeof by !== "string" || by === "" || (dir !== "asc" && dir !== "desc")) return "corrupt";
    return { by, dir };
  } catch {
    return "corrupt";
  }
}

/** Grava a ordem escolhida; `null` (a ordem padrão) apaga a chave. */
export function writeStoredSort(id: string, state: SortState): void {
  writeRaw(storageKey(id), state ? JSON.stringify({ by: state.by, dir: state.dir }) : null);
  // A escolha antiga sai junto: sem a chave nova (a ordem padrão), ela voltaria a valer na leitura.
  forgetLegacy(id);
  notify(id);
}

export function subscribeSort(id: string, listener: () => void): () => void {
  const set = listeners.get(id) ?? new Set();
  set.add(listener);
  listeners.set(id, set);
  return () => {
    set.delete(listener);
    if (set.size === 0) listeners.delete(id);
  };
}

/**
 * As escolhas antigas, que eram visão (`prumo.view.…`) e viraram ordem. Ao
 * montar, se a chave nova não existe e a antiga existe: traduz, grava a nova
 * e apaga a antiga. Valor antigo que era o padrão (ou desconhecido) só apaga.
 */
const LEGACY: Readonly<Record<string, { key: string; values: Readonly<Record<string, SortOrder | null>> }>> = {
  "risco.ativos": { key: "risco.por-ativo", values: { peso: { by: "weight", dir: "desc" }, risco: null } },
  "estrategias.rendimento": { key: "estrategias.rendimento", values: { gap: { by: "base_gap", dir: "desc" }, class: null } },
  "cesta.regua": { key: "estrategias.cesta", values: { ticker: { by: "symbol", dir: "asc" }, rule: null } },
};

function readLegacy(key: string): string | null {
  try {
    return window.localStorage.getItem(key);
  } catch {
    return null;
  }
}

function removeLegacy(key: string): void {
  try {
    window.localStorage.removeItem(key);
  } catch {
    // Bloqueado: não havia o que apagar.
  }
}

/** Apaga a escolha antiga da tabela, se ela tinha uma. */
function forgetLegacy(id: string): void {
  const legacy = LEGACY[id];
  if (legacy) removeLegacy(VIEW_CHOICE_PREFIX + legacy.key);
}

/**
 * A escolha antiga já traduzida, só lendo (nada é gravado): é o que a tabela
 * mostra no primeiro quadro, antes de `prepareStoredSort` gravar a chave nova
 * no efeito. `null` quando não há escolha antiga ou ela era o padrão.
 */
export function legacySortFor(id: string): string | null {
  const legacy = LEGACY[id];
  if (!legacy) return null;
  const old = readLegacy(VIEW_CHOICE_PREFIX + legacy.key);
  const translated = old === null ? null : (legacy.values[old] ?? null);
  return translated ? JSON.stringify(translated) : null;
}

/**
 * O que roda uma vez, no efeito de montagem da tabela: traduz a escolha antiga
 * (e a apaga, mesmo quando a chave nova já existe e vence) e apaga a chave
 * corrompida (JSON inválido ou sentido desconhecido). Uma chave válida com
 * campo que não existe agora fica (a coluna pode só estar ausente nesta
 * visita); quem decide isso é o `useSort`, que conhece os campos.
 */
export function prepareStoredSort(id: string): void {
  const legacy = LEGACY[id];
  if (legacy) {
    const old = readLegacy(VIEW_CHOICE_PREFIX + legacy.key);
    const translated = old === null ? null : (legacy.values[old] ?? null);
    if (translated && readRawSort(id) === null) writeRaw(storageKey(id), JSON.stringify(translated));
    forgetLegacy(id);
  }
  if (parseStoredSort(readRawSort(id)) === "corrupt") writeRaw(storageKey(id), null);
}

/** Para os testes: esquece a ordem guardada na memória (a do armazenamento bloqueado). */
export function resetSortMemory(): void {
  memory.clear();
}
