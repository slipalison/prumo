import { useReducedMotion } from "motion/react";
import { useCallback } from "react";

/**
 * O estado de partida das marcas que entram desenhando (barra do zero, arco
 * vazio, recorte fechado): `const enter = useEntrance()` e
 * `initial={enter({ width: 0 })}`.
 *
 * Para quem pediu menos movimento no sistema, `enter` devolve `false` — a
 * marca nasce já no estado final. O `MotionConfig reducedMotion="user"` só
 * segura transformações, e essas entradas animam atributo (largura, altura,
 * traço), que ele deixaria passar.
 */
export function useEntrance(): <T extends object>(from: T) => T | false {
  const reduce = useReducedMotion();
  return useCallback(<T extends object>(from: T): T | false => (reduce ? false : from), [reduce]);
}
