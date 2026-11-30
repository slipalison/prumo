import { useCallback, useState } from "react";

/** Prefixo das visões lembradas neste navegador (`prumo.view.<painel>`). */
export const VIEW_CHOICE_PREFIX = "prumo.view.";

/** A visão guardada para o painel `key`, se ainda for uma das opções. */
export function readViewChoice<T extends string>(key: string, options: readonly T[]): T | undefined {
  try {
    const stored = window.localStorage.getItem(VIEW_CHOICE_PREFIX + key);
    return options.find((option) => option === stored);
  } catch {
    return undefined;
  }
}

export function saveViewChoice(key: string, value: string): void {
  try {
    window.localStorage.setItem(VIEW_CHOICE_PREFIX + key, value);
  } catch {
    // Armazenamento bloqueado (aba privada estrita): a escolha vale até recarregar.
  }
}

/**
 * A visão escolhida de um painel com mais de uma forma de ver o mesmo dado,
 * lembrada entre visitas. `fallback` é a visão principal: a que responde a
 * pergunta do painel.
 */
export function useViewChoice<T extends string>(key: string, options: readonly T[], fallback: T): [T, (value: T) => void] {
  const [value, setValue] = useState<T>(() => readViewChoice(key, options) ?? fallback);
  const choose = useCallback(
    (next: T) => {
      setValue(next);
      saveViewChoice(key, next);
    },
    [key],
  );
  return [value, choose];
}
