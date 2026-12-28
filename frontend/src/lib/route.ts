import { useCallback, useEffect, useSyncExternalStore } from "react";
import { replaceHash } from "./historyEntry";

/**
 * Endereços que mudaram de lugar e continuam abrindo (docs/design.md,
 * "Navegação"): a chave é o começo do endereço antigo, o valor é o começo do
 * novo. O que vem depois (o símbolo de `analise/ativo/PETR4`) e a consulta
 * (`?ativos=…`) seguem junto. Só o que existiu como endereço entra aqui.
 *
 * - `metas`, `criterios`: viraram seções de Ajustes.
 * - `ajustes/saude`: a "Saúde da carteira" virou as regras da Análise.
 * - Revisão de usabilidade: o que estava em Ajustes sem ser ajuste (Objetivos e
 *   calculadoras, Impostos, Importar da B3, Carteiras) ganhou lugar próprio; o
 *   mercado saiu de dentro da Análise.
 * - `renda/agenda`: a Agenda chegou a morar dentro da Renda e voltou a ser área
 *   própria, no endereço de sempre (`#/agenda`).
 */
export const LEGACY_PATHS: Readonly<Record<string, string>> = {
  metas: "ajustes/metas",
  criterios: "ajustes/criterios",
  "ajustes/saude": "ajustes/analise",
  "ajustes/objetivos": "planejar/objetivos",
  "ajustes/impostos": "impostos",
  "ajustes/importar-b3": "carteira/importar-b3",
  "ajustes/carteiras": "carteira/gerenciar",
  "analise/comparar": "mercado/comparar",
  "analise/rastreador": "mercado/rastreador",
  "analise/seguidos": "mercado/seguidos",
  "analise/ativo": "mercado/ativo",
  "renda/agenda": "agenda",
};

/** `#/ajustes/metas?x=1` → `{ path: "ajustes/metas", query: "?x=1" }`. */
function splitHash(hash: string): { path: string; query: string } {
  const body = hash.replace(/^#\/?/, "");
  const at = body.indexOf("?");
  return at === -1 ? { path: body, query: "" } : { path: body.slice(0, at), query: body.slice(at) };
}

/**
 * Para onde um endereço antigo aponta hoje (`analise/ativo/PETR4` →
 * `mercado/ativo/PETR4`); `null` se o endereço já é o de hoje. O começo mais
 * longo vence (`ajustes/objetivos` antes de `ajustes`).
 */
function legacyTarget(segments: readonly string[]): string[] | null {
  for (let length = Math.min(segments.length, 2); length >= 1; length -= 1) {
    const target = LEGACY_PATHS[segments.slice(0, length).join("/")];
    if (target !== undefined) return [...target.split("/"), ...segments.slice(length)];
  }
  return null;
}

/**
 * O endereço de hoje de um hash antigo, com o resto do caminho e a consulta
 * preservados (`#/analise/comparar?ativos=A,B` → `#/mercado/comparar?ativos=A,B`);
 * `null` se o hash já é o de hoje.
 */
export function canonicalHash(hash: string): string | null {
  const { path, query } = splitHash(hash);
  const target = legacyTarget(path.split("/").filter(Boolean));
  return target ? `#/${target.join("/")}${query}` : null;
}

/** `#/ajustes/metas?x=1` → `["ajustes", "metas"]`, com os endereços antigos já traduzidos. */
export function hashSegments(hash: string): string[] {
  const segments = splitHash(hash).path.split("/").filter(Boolean);
  return legacyTarget(segments) ?? segments;
}

/**
 * `#/carteira` → `carteira`. `ids` é a lista de áreas do app (`app/routes.tsx`);
 * qualquer outra coisa cai na primeira, a abertura.
 */
export function parseRoute<Id extends string>(hash: string, ids: readonly Id[]): Id {
  const first = hashSegments(hash)[0] ?? "";
  return ids.find((id) => id === first) ?? (ids[0] as Id);
}

/** `#/ajustes/metas` → `metas`; sem segundo trecho, `null`. */
export function parseSection(hash: string): string | null {
  return hashSegments(hash)[1] ?? null;
}

/** `#/mercado/comparar?ativos=A,B` → `URLSearchParams` com `ativos`. */
export function hashQuery(hash: string): URLSearchParams {
  return new URLSearchParams(splitHash(hash).query);
}

function subscribe(onChange: () => void): () => void {
  window.addEventListener("hashchange", onChange);
  return () => window.removeEventListener("hashchange", onChange);
}

const snapshot = () => window.location.hash;

/** `navigate("carteira")` ou `navigate("ajustes/metas")`. */
export function navigate(path: string): void {
  window.location.hash = `#/${path}`;
}

/** O hash da página, atualizado quando ele muda. */
export function useHash(): string {
  return useSyncExternalStore(subscribe, snapshot, () => "");
}

/**
 * A área de agora, entre as de `ids`, e a página dentro dela (`null` sem o
 * segundo trecho). Um endereço antigo (`#/metas`, `#/renda/agenda`) já abre no lugar
 * certo e é trocado pelo novo, sem entrada nova no histórico.
 */
export function useRoute<Id extends string>(ids: readonly Id[]): { id: Id; section: string | null; go: (path: string) => void } {
  const hash = useHash();
  const go = useCallback((path: string) => navigate(path), []);

  useEffect(() => {
    const target = canonicalHash(hash);
    if (target) replaceHash(target);
  }, [hash]);

  return { id: parseRoute(hash, ids), section: parseSection(hash), go };
}
