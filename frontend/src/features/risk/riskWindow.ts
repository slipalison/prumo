import { useCallback, useSyncExternalStore } from "react";
import type { RiskWindow } from "../../api/riskTypes";
import { WINDOW_PARAM, WINDOWS } from "./riskFormat";

/*
 * A janela do Risco vale para as três páginas dele ("quanto oscila e cai", "o
 * que anda junto" e "de onde vem"): quem escolhe 2 anos numa continua em 2
 * anos na outra. Cada página é uma tela que nasce de novo ao trocar de aba,
 * então a escolha mora aqui, fora delas. Só na memória: ao recarregar volta
 * aos 12 meses, como sempre foi.
 */

/** A janela em que o Risco abre. */
export const DEFAULT_WINDOW: RiskWindow = "12m";

let current: RiskWindow = DEFAULT_WINDOW;
const listeners = new Set<() => void>();

function subscribe(onChange: () => void): () => void {
  listeners.add(onChange);
  return () => listeners.delete(onChange);
}

/** Troca a janela das três páginas. */
export function setRiskWindow(next: RiskWindow): void {
  if (next === current) return;
  current = next;
  for (const listener of listeners) listener();
}

/** Volta aos 12 meses (para os testes, que dividem o módulo). */
export function resetRiskWindow(): void {
  setRiskWindow(DEFAULT_WINDOW);
}

/** A janela que um endereço pede (`?janela=24m`); `null` se não pede ou não é uma das cinco. */
export function windowFromQuery(query: URLSearchParams): RiskWindow | null {
  const asked = query.get(WINDOW_PARAM);
  return WINDOWS.find((w) => w.id === asked)?.id ?? null;
}

/** A janela escolhida no Risco e como trocá-la. */
export function useRiskWindow(): [RiskWindow, (next: RiskWindow) => void] {
  const value = useSyncExternalStore(
    subscribe,
    () => current,
    () => DEFAULT_WINDOW,
  );
  const set = useCallback((next: RiskWindow) => setRiskWindow(next), []);
  return [value, set];
}
