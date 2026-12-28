import { useRef, useState, type FocusEvent } from "react";
import type { RankedRow, Ranking } from "./movers";

type Held = Pick<Ranking, "up" | "down">;

/** A mesma linha com o número de agora; quem deixou de ter variação fica com a última. */
function refresh(rows: readonly RankedRow[], ranking: Ranking): RankedRow[] {
  const latest = new Map(ranking.rows.map((row) => [row.key, row]));
  return rows.map((row) => ({ ...row, changePercent: latest.get(row.key)?.changePercent ?? row.changePercent }));
}

/**
 * Segura a ordem das altas e baixas enquanto o ponteiro ou o foco está na lista:
 * um link não pode fugir do dedo. Só a ordem espera; os números continuam ao
 * vivo. Ao sair, a lista vai para a ordem de agora.
 */
export function useSteadyRanking(ranking: Ranking) {
  const [held, setHeld] = useState<Held | null>(null);
  const inside = useRef({ pointer: false, focus: false });

  const update = (change: Partial<{ pointer: boolean; focus: boolean }>) => {
    Object.assign(inside.current, change);
    const reading = inside.current.pointer || inside.current.focus;
    setHeld((current) => (reading ? (current ?? { up: ranking.up, down: ranking.down }) : null));
  };

  return {
    shown: held ? { up: refresh(held.up, ranking), down: refresh(held.down, ranking) } : ranking,
    handlers: {
      onPointerEnter: () => update({ pointer: true }),
      onPointerLeave: () => update({ pointer: false }),
      onFocus: () => update({ focus: true }),
      onBlur: (event: FocusEvent<HTMLElement>) => {
        if (!event.currentTarget.contains(event.relatedTarget)) update({ focus: false });
      },
    },
  };
}
