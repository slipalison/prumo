import { useCallback, useSyncExternalStore } from "react";

/** Onde a escolha de ver ou não o "como ler" fica guardada neste navegador. */
export const HOW_TO_READ_KEY = "prumo.how-to-read";

const listeners = new Set<() => void>();

function read(): boolean {
  try {
    return window.localStorage.getItem(HOW_TO_READ_KEY) !== "off";
  } catch {
    return true;
  }
}

function subscribe(onChange: () => void): () => void {
  listeners.add(onChange);
  return () => listeners.delete(onChange);
}

/**
 * Se o "como ler" das análises fica à vista (o padrão) ou recolhido ao ⓘ. Vale
 * para todas as telas de uma vez e é lembrado: quem já sabe ler desliga uma
 * vez. O que o número da pessoa significa fica à vista de qualquer jeito
 * (docs/design.md, "Como ler").
 */
export function useHowToRead(): [boolean, (shown: boolean) => void] {
  const shown = useSyncExternalStore(subscribe, read, () => true);
  const set = useCallback((next: boolean) => {
    try {
      if (next) window.localStorage.removeItem(HOW_TO_READ_KEY);
      else window.localStorage.setItem(HOW_TO_READ_KEY, "off");
    } catch {
      // Armazenamento bloqueado: a escolha não é lembrada.
    }
    for (const listener of listeners) listener();
  }, []);
  return [shown, set];
}
