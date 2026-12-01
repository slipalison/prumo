import { createContext, useCallback, useContext, useEffect, useRef, useState } from "react";

/**
 * A ligação entre o seletor de visão e o painel onde ele está: quando a
 * escolha do `Segmented` muda, o corpo do `Panel` reentra com a transição de
 * troca de visão (`.panel__body[data-swap]`, `styles/layout.css`), em vez do
 * corte seco. Todo painel com seletor ganha isso sem pedir.
 *
 * O corpo não é remontado: só a animação recomeça (o atributo alterna entre
 * "a" e "b", cada um com o seu `@keyframes` de mesmo desenho). Campo, foco e
 * estado de quem está no painel ficam como estavam.
 */
const ViewSwapContext = createContext<(() => void) | null>(null);

export const ViewSwapProvider = ViewSwapContext.Provider;

export type SwapPhase = "a" | "b" | undefined;

/** Do lado do painel: a fase de agora (vai no `data-swap` do corpo) e o gatilho que a alterna. */
export function useViewSwapHost(): { phase: SwapPhase; trigger: () => void } {
  const [phase, setPhase] = useState<SwapPhase>(undefined);
  const trigger = useCallback(() => setPhase((current) => (current === "a" ? "b" : "a")), []);
  return { phase, trigger };
}

/** Do lado do seletor: avisa o painel quando a escolha muda (nunca na montagem). */
export function useViewSwapSignal(value: string): void {
  const trigger = useContext(ViewSwapContext);
  const previous = useRef(value);
  useEffect(() => {
    if (previous.current === value) return;
    previous.current = value;
    trigger?.();
  }, [value, trigger]);
}
