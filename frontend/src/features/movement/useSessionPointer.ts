import { useRef, useState, type PointerEvent } from "react";

/** O quanto o dedo pode andar entre encostar e soltar e ainda ser um toque, não uma rolagem. */
const TAP_SLACK = 8;

/**
 * O pregão sob o ponteiro num desenho de um por coluna: apontar lê, tocar (sem
 * arrastar) escolhe. No teclado, quem escolhe é o seletor de pregão: 60 colunas
 * não viram 60 paradas.
 */
export function useSessionPointer(count: number, left: number, slot: number, onPick: (index: number) => void) {
  const [pointed, setPointed] = useState<number | null>(null);
  const pressed = useRef<{ x: number; y: number } | null>(null);

  const indexAt = (event: PointerEvent<HTMLElement>) => {
    const box = event.currentTarget.getBoundingClientRect();
    return Math.min(Math.max(Math.floor((event.clientX - box.left - left) / slot), 0), count - 1);
  };

  const plotProps = {
    onPointerMove: (event: PointerEvent<HTMLElement>) => setPointed(indexAt(event)),
    onPointerLeave: () => setPointed(null),
    onPointerCancel: () => {
      pressed.current = null;
      setPointed(null);
    },
    onPointerDown: (event: PointerEvent<HTMLElement>) => {
      pressed.current = { x: event.clientX, y: event.clientY };
    },
    onPointerUp: (event: PointerEvent<HTMLElement>) => {
      const from = pressed.current;
      pressed.current = null;
      if (from && count > 0 && Math.hypot(event.clientX - from.x, event.clientY - from.y) <= TAP_SLACK) onPick(indexAt(event));
    },
  };

  return { pointed: pointed !== null && pointed < count ? pointed : null, plotProps };
}
