import { useLayoutEffect, useRef, useState } from "react";
import type { MovementDay } from "../../api/movementTypes";
import { cx } from "../../lib/cx";
import { staggerIndex } from "../../lib/motion";
import { placeBandName, placePair, rulerOf, type LabelPlace, type Ruler, type RulerMark } from "./movementDrawing";
import { rulerSummary } from "./movementStory";
import "./movement.css";

/** Em cima, o papel; embaixo, as referências. */
const TOP: ReadonlySet<RulerMark["id"]> = new Set(["close", "average"]);

type Placed = { labels: Record<string, LabelPlace>; bandName: number };

/** Mede os rótulos de cada beira e o nome da faixa, e diz onde cada um fica. */
function measure(node: HTMLElement, ruler: Ruler): Placed | null {
  const width = node.clientWidth;
  if (width <= 0) return null;
  const boxes = (top: boolean) =>
    ruler.marks
      .filter((mark) => TOP.has(mark.id) === top)
      .map((mark) => ({ id: mark.id, x: (mark.x / 100) * width, width: node.querySelector<HTMLElement>(`[data-label-for="${mark.id}"]`)?.offsetWidth ?? 0 }));
  const name = node.querySelector<HTMLElement>("[data-band-name]")?.offsetWidth ?? 0;
  const references = boxes(false);
  const band = ruler.band ? { left: (ruler.band.left / 100) * width, width: (ruler.band.width / 100) * width } : { left: 0, width: 0 };
  return {
    labels: { ...placePair(width, boxes(true)), ...placePair(width, references) },
    bandName: placeBandName(
      width,
      band,
      references.map((box) => box.x),
      name,
    ),
  };
}

/** Quantas faixas de rótulo uma beira pede. */
const lanesOf = (labels: Placed["labels"] | undefined, marks: readonly RulerMark[]) => (marks.some((mark) => labels?.[mark.id]?.lane === 1) ? 2 : 1);

function Labels({ marks, placed, side }: Readonly<{ marks: readonly RulerMark[]; placed: Placed | null; side: "top" | "bottom" }>) {
  return (
    <div className={cx("day-ruler__edge", `day-ruler__edge--${side}`)} data-lanes={lanesOf(placed?.labels, marks)} aria-hidden="true">
      {marks.map((mark) => {
        const place = placed?.labels[mark.id];
        return (
          <span
            key={mark.id}
            className="day-ruler__label chart-fade"
            data-label-for={mark.id}
            data-lane={place?.lane ?? 0}
            style={{ ...(place ? { left: place.left } : { left: `${mark.x}%`, translate: "-50% 0" }), ...staggerIndex(3) }}
          >
            {mark.label} {mark.text && <b>{mark.text}</b>}
          </span>
        );
      })}
    </div>
  );
}

/**
 * A régua do dia: a faixa é o dia comum do papel (o mercado, mais ou menos duas
 * vezes o que ele costuma), e o fechamento fora dela é a própria regra
 * desenhada. O traço da véspera ao fechamento é o quanto ele andou. Em cima, o
 * papel (fechamento cheio, preço médio vazado); embaixo, as referências (a
 * véspera e o mercado). Os rótulos são medidos antes de pintar: cada um fica
 * colado na sua marca, sem encostar no vizinho.
 */
export function DayRuler({ day }: Readonly<{ day: MovementDay }>) {
  const ref = useRef<HTMLElement>(null);
  const [placed, setPlaced] = useState<Placed | null>(null);

  useLayoutEffect(() => {
    const node = ref.current;
    if (!node) return;
    const update = () => setPlaced(measure(node, rulerOf(day)));
    update();
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(update);
    observer.observe(node);
    return () => observer.disconnect();
  }, [day]);

  const { band, marks } = rulerOf(day);
  const at = (id: RulerMark["id"]) => marks.find((mark) => mark.id === id)?.x ?? 0;
  const [close, previous] = [at("close"), at("previous")];
  return (
    <figure ref={ref} className="day-ruler">
      <figcaption className="sr-only">{rulerSummary(day)}</figcaption>
      <Labels marks={marks.filter((mark) => TOP.has(mark.id))} placed={placed} side="top" />
      <div className="day-ruler__plot" aria-hidden="true">
        {band && <span className="day-ruler__band chart-fade" style={{ left: `${band.left}%`, width: `${band.width}%` }} />}
        {band && (
          <span className="day-ruler__band-name chart-fade" data-band-name="" style={placed ? { left: placed.bandName } : { left: `${band.left}%` }}>
            dia comum
          </span>
        )}
        <span
          className={cx("day-ruler__move chart-grow-x", close < previous && "chart-grow-x--end")}
          style={{ left: `${Math.min(close, previous)}%`, width: `${Math.abs(close - previous)}%` }}
        />
        {marks.map((mark, index) => (
          <span
            key={mark.id}
            className="day-ruler__mark chart-fade"
            data-mark={mark.id}
            data-lane={placed?.labels[mark.id]?.lane ?? 0}
            style={{ left: `${mark.x}%`, ...staggerIndex(4 - index) }}
          />
        ))}
      </div>
      <Labels marks={marks.filter((mark) => !TOP.has(mark.id))} placed={placed} side="bottom" />
    </figure>
  );
}
