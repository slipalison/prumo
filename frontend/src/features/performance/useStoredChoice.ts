import { useState } from "react";

/**
 * Uma escolha de visão lembrada neste navegador: a visão alternativa de um
 * painel fica a um clique, e quem escolheu "Acumulado" volta a encontrá-lo
 * (regra do dono: o seletor de visão lembra a escolha). É conveniência de
 * quem vê: sem `localStorage` (janela privada, armazenamento bloqueado), vale
 * o padrão e nada quebra. Valor guardado que não é uma das opções é ignorado.
 *
 * Helper da frente do Desempenho; quem integra promove para `lib/` se outra
 * tela também tiver seletor de visão.
 */
export function useStoredChoice<T extends string>(key: string, options: readonly T[], fallback: T): [T, (next: T) => void] {
  const [value, setValue] = useState<T>(() => readChoice(key, options, fallback));
  const choose = (next: T) => {
    setValue(next);
    try {
      window.localStorage.setItem(key, next);
    } catch {
      // Armazenamento bloqueado: a escolha vale até sair da tela.
    }
  };
  return [value, choose];
}

function readChoice<T extends string>(key: string, options: readonly T[], fallback: T): T {
  try {
    const stored = window.localStorage.getItem(key);
    return options.find((option) => option === stored) ?? fallback;
  } catch {
    return fallback;
  }
}
