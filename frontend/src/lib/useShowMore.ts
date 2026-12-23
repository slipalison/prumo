import { useLayoutEffect, useRef, useState, useTransition } from "react";

export type ShowMoreControl = {
  /** Quantos itens a lista desenha agora. */
  shown: number;
  total: number;
  step: number;
  more: () => void;
  all: () => void;
  /** As linhas pedidas ainda estão sendo desenhadas. */
  pending: boolean;
};

type ShowMoreOptions = {
  /** Quantos itens a lista tem, já filtrada e na ordem. */
  total: number;
  /** Quantos aparecem no começo e a cada "Mostrar mais". */
  step: number;
  /** Tudo o que, ao mudar, faz a lista voltar ao começo: filtro, ordem, período. */
  resetKey: string;
  /** Põe o foco no item desta posição, o primeiro dos que acabaram de aparecer. */
  focusItem: (index: number) => void;
};

/**
 * Uma lista comprida que está inteira no aparelho e aparece aos poucos. Quem
 * chama filtra e ordena a lista **inteira** e só depois corta em `shown`: a
 * ordem nunca vale só para as linhas à vista. A lista do servidor continua na
 * paginação dele (Aportes, régua da Cesta).
 */
export function useShowMore({ total, step, resetKey, focusItem }: ShowMoreOptions): ShowMoreControl {
  const [pages, setPages] = useState({ key: resetKey, count: 1 });
  const [pending, startTransition] = useTransition();
  const from = useRef<number | null>(null);
  // Outra lista (filtro, ordem, período): volta ao começo no mesmo desenho, sem um quadro da lista comprida.
  if (pages.key !== resetKey) setPages({ key: resetKey, count: 1 });
  const count = pages.key === resetKey ? pages.count : 1;
  const shown = Math.min(total, step * count);
  useLayoutEffect(() => {
    const index = from.current;
    if (index === null || shown <= index) return;
    from.current = null;
    focusItem(index);
  }, [shown, focusItem]);
  const show = (next: number) => {
    from.current = shown;
    startTransition(() => setPages({ key: resetKey, count: next }));
  };
  return { shown, total, step, more: () => show(count + 1), all: () => show(Infinity), pending };
}
