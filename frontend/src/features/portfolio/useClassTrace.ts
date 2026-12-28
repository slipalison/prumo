import { useState, type FocusEvent, type MouseEvent, type PointerEvent } from "react";
import type { AssetClass } from "../../api/types";
import { jumpToSection } from "../../lib/jumpTo";

/** O `id` do título do painel de uma classe, embaixo do quadro: é aonde o quadro leva. */
export const classHeadingId = (assetClass: AssetClass) => `class-${assetClass}`;

/** Rola até o painel da classe e põe o foco no título dele. */
export const goToClass = (assetClass: AssetClass) => jumpToSection(classHeadingId(assetClass));

/**
 * A classe da marca sob o ponteiro (`data-class`), dentro do desenho: `null`
 * numa marca que não é de classe nenhuma (o miolo dos anéis) e `undefined` fora
 * delas (o vão entre duas classes, que não muda a apontada).
 */
function classUnder(target: EventTarget): AssetClass | null | undefined {
  const mark = target instanceof Element ? target.closest<HTMLElement | SVGElement>("[data-class]") : null;
  if (!mark) return undefined;
  return (mark.dataset.class as AssetClass | "") || null;
}

/**
 * A classe apontada no quadro da meta, pelo desenho ou pela célula dela: ela
 * acende inteira e as outras recuam. O toque leva aos ativos da classe. O
 * desenho responde como as células, mas quem tem nome, foco e alvo de 44 px são
 * elas (uma fatia de 3% tem 9 px no celular).
 *
 * A ordem das classes espera enquanto alguém aponta ou está com o foco no
 * quadro: o preço ao vivo não tira o alvo de baixo do dedo.
 */
export function useClassTrace(order: readonly AssetClass[]) {
  const [active, setActive] = useState<AssetClass | null>(null);
  const [held, setHeld] = useState<readonly AssetClass[] | null>(null);

  const point = (assetClass: AssetClass | null) => {
    setActive(assetClass);
    setHeld((current) => (assetClass === null ? null : (current ?? order)));
  };

  return {
    active,
    order: held ?? order,
    /** No desenho inteiro (`aria-hidden`): as marcas se identificam por `data-class`. */
    drawing: {
      onPointerOver: (event: PointerEvent<Element>) => {
        const over = classUnder(event.target);
        if (over !== undefined) point(over);
      },
      onPointerLeave: () => point(null),
      onClick: (event: MouseEvent<Element>) => {
        const picked = classUnder(event.target);
        if (picked) goToClass(picked);
      },
    },
    /** Na célula de uma classe: o botão que leva aos ativos dela. */
    cell: (assetClass: AssetClass) => ({
      onPointerEnter: () => point(assetClass),
      onPointerLeave: () => point(null),
      onFocus: (event: FocusEvent<HTMLElement>) => {
        if (event.currentTarget.matches(":focus-visible")) point(assetClass);
      },
      onBlur: () => point(null),
      onClick: () => goToClass(assetClass),
    }),
  };
}

export type ClassTrace = ReturnType<typeof useClassTrace>;
