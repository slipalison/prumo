import { useEffect, useState, type RefObject } from "react";

type NearViewportOptions = {
  /**
   * Quão longe da tela o elemento já conta como "perto" (o `rootMargin` do
   * `IntersectionObserver`). O padrão é uma tela inteira abaixo e acima: a
   * seção monta antes de a pessoa chegar nela, e o dado já está lá.
   */
  rootMargin?: string;
  /** Só começa a observar quando `true` (ex.: depois de a primeira tela ter chegado). */
  enabled?: boolean;
};

/**
 * Se o elemento já chegou perto da tela. Uma vez perto, fica perto: a seção que
 * montou não desmonta ao rolar para longe. Serve para as seções de baixo de uma
 * página longa montarem (e pedirem o dado) só quando a rolagem chega perto,
 * em vez de dispararem todas na abertura. Sem `IntersectionObserver` (navegador
 * antigo), tudo já conta como perto: a página fica como sempre foi.
 */
export function useNearViewport(ref: RefObject<Element | null>, { rootMargin = "100% 0px", enabled = true }: NearViewportOptions = {}): boolean {
  const [near, setNear] = useState(() => typeof IntersectionObserver === "undefined");

  useEffect(() => {
    if (near || !enabled) return;
    const node = ref.current;
    if (!node) return;
    const observer = new IntersectionObserver(
      (entries) => {
        if (!entries.some((entry) => entry.isIntersecting)) return;
        setNear(true);
        observer.disconnect();
      },
      { rootMargin },
    );
    observer.observe(node);
    return () => observer.disconnect();
  }, [near, enabled, rootMargin, ref]);

  return near;
}
