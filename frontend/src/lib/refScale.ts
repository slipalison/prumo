import { niceScale } from "./chartScale";

/*
 * A geometria da régua do preço (`PriceRefScale`): onde cada rótulo fica e até
 * onde vai a escala. Funções puras, testadas sem desenhar.
 */

/** Folga mínima entre dois rótulos na mesma faixa, em px. */
const LABEL_GAP = 8;

export type LabelBox = { id: string; x: number; width: number };
export type Placement = { lanes: 1 | 2; left: Record<string, { left: number; lane: 0 | 1 }> };

/**
 * Onde cada rótulo fica (px): centrado no traço e preso dentro da largura; se
 * encosta no anterior, sobe para a faixa de cima (a régua ganha duas faixas).
 * Na faixa de cima, se ainda encosta, anda para a direita.
 */
export function placeLabels(width: number, boxes: readonly LabelBox[]): Placement {
  const sorted = [...boxes].sort((a, b) => a.x - b.x);
  const edge = [-Infinity, -Infinity];
  const left: Placement["left"] = {};
  for (const box of sorted) {
    let start = Math.min(Math.max(box.x - box.width / 2, 0), Math.max(width - box.width, 0));
    const lane: 0 | 1 = start >= (edge[0] ?? 0) + LABEL_GAP ? 0 : 1;
    if (lane === 1 && start < (edge[1] ?? 0) + LABEL_GAP) start = Math.min((edge[1] ?? 0) + LABEL_GAP, Math.max(width - box.width, 0));
    edge[lane] = start + box.width;
    left[box.id] = { left: start, lane };
  }
  return { lanes: Object.values(left).some((place) => place.lane === 1) ? 2 : 1, left };
}

/** Folga acima do maior valor: o traço da ponta nunca encosta no fim do trilho, onde pareceria o fim da barra. */
const HEADROOM = 1.05;

/** A escala da régua: de 0 até o topo arredondado, com folga acima do maior valor. */
export function scaleMax(price: number | null, values: readonly number[]): number {
  const all = [...(price === null ? [] : [price]), ...values];
  return niceScale([...all, Math.max(...all) * HEADROOM], { includeZero: true, count: 6 }).max;
}
