import { useLayoutEffect, useRef, type RefObject } from "react";
import { DURATION, EASE_OUT } from "./motion";

type Box = { x: number; y: number; w: number; h: number };

function reducedMotion(): boolean {
  return typeof window.matchMedia === "function" && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
}

/**
 * O destaque que desliza de um item ao outro de uma lista (a placa da área no
 * trilho, o traço da página na subnavegação). A marca mora no item de agora;
 * quando ele muda, a marca nova parte do lugar e do tamanho da antiga e vai ao
 * dela (FLIP).
 *
 * Pelo WAAPI e só com `transform`: a animação roda no compositor e continua
 * lisa enquanto a tela nova monta (uma mola do `motion` roda no fio principal
 * e era engolida pela montagem: medido, o trilho saltava sem quadro
 * intermediário). Duração e curva são as de "valor que muda de lugar"
 * (`DURATION.slow`, `EASE_OUT`). Quem pede menos movimento recebe o salto.
 *
 * A posição guardada é relativa à lista (`<ul>`, o `role="tablist"` das
 * abas de uma folha ou o `<fieldset>` do segmentado), para a rolagem da página e
 * do trilho não contarem; atualiza quando a janela muda e quando as fontes
 * chegam. Trocar de `group` (outra área, na subnavegação) não desliza: a
 * marca nasce no lugar, porque a lista é outra.
 */
export function useSlidingMark(key: string, group = ""): RefObject<HTMLSpanElement | null> {
  const ref = useRef<HTMLSpanElement | null>(null);
  const last = useRef<(Box & { group: string }) | null>(null);

  useLayoutEffect(() => {
    const mark = ref.current;
    const list = mark?.closest<HTMLElement>("ul, [role='tablist'], fieldset");
    if (!mark || !list) return undefined;
    const measure = (): Box => {
      const own = mark.getBoundingClientRect();
      const frame = list.getBoundingClientRect();
      return { x: own.left - frame.left + list.scrollLeft, y: own.top - frame.top + list.scrollTop, w: own.width, h: own.height };
    };
    const now = measure();
    const from = last.current;
    last.current = { ...now, group };
    const moved = from !== null && from.group === group && from.w > 0 && from.h > 0 && (from.x !== now.x || from.y !== now.y || from.w !== now.w || from.h !== now.h);
    if (moved && now.w > 0 && now.h > 0 && typeof mark.animate === "function" && !reducedMotion()) {
      const dx = from.x - now.x;
      const dy = from.y - now.y;
      const sx = from.w / now.w;
      const sy = from.h / now.h;
      mark.animate([{ transform: `translate(${dx}px, ${dy}px) scale(${sx}, ${sy})` }, { transform: "none" }], {
        duration: DURATION.slow * 1000,
        easing: `cubic-bezier(${EASE_OUT.join(", ")})`,
      });
    }
    const refresh = () => {
      if (ref.current === mark && mark.isConnected) last.current = { ...measure(), group };
    };
    window.addEventListener("resize", refresh);
    void document.fonts?.ready.then(refresh);
    return () => window.removeEventListener("resize", refresh);
  }, [key, group]);

  return ref;
}
