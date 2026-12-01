import { useEffect, useLayoutEffect, useRef, type RefObject } from "react";
import { DURATION, EASE_OUT } from "../../lib/motion";

function reducedMotion(): boolean {
  return typeof window.matchMedia === "function" && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
}

/**
 * A folha que muda de conteúdo sem saltar de tamanho: quando `key` muda (a aba
 * aberta), a folha (`.sheet` em volta de quem recebe o `ref`) vai da altura de
 * antes à de agora em `DURATION.base`, com a curva de entrada, em vez de pular.
 *
 * É a única animação de altura do app, de propósito: um elemento só, por um
 * gesto da pessoa (trocar de aba), 200 ms — e a folha é centrada, então sem ela
 * as duas bordas pulavam ao mesmo tempo. A altura guardada acompanha o
 * conteúdo que chega depois (fundamentos, proventos) sem animar: só a troca de
 * aba desliza. Quem pede menos movimento recebe a troca seca.
 */
export function useSheetHeightGlide(key: string): RefObject<HTMLDivElement | null> {
  const ref = useRef<HTMLDivElement | null>(null);
  const last = useRef<number | null>(null);
  const running = useRef<Animation | null>(null);

  useEffect(() => {
    const sheet = ref.current?.closest<HTMLElement>(".sheet");
    if (!sheet || typeof ResizeObserver === "undefined") return undefined;
    const observer = new ResizeObserver(() => {
      if (!running.current) last.current = sheet.offsetHeight;
    });
    observer.observe(sheet);
    return () => observer.disconnect();
  }, []);

  useLayoutEffect(() => {
    const sheet = ref.current?.closest<HTMLElement>(".sheet");
    if (!sheet) return;
    // No meio de uma troca, parte de onde a folha está agora (a altura animada).
    const from = running.current ? sheet.getBoundingClientRect().height : last.current;
    running.current?.cancel();
    running.current = null;
    const now = sheet.offsetHeight;
    last.current = now;
    if (from === null || Math.abs(from - now) < 2 || typeof sheet.animate !== "function" || reducedMotion()) return;
    const glide = sheet.animate([{ height: `${from}px` }, { height: `${now}px` }], {
      duration: DURATION.base * 1000,
      easing: `cubic-bezier(${EASE_OUT.join(", ")})`,
    });
    running.current = glide;
    const done = () => {
      if (running.current === glide) running.current = null;
    };
    glide.onfinish = done;
    glide.oncancel = done;
  }, [key]);

  return ref;
}
