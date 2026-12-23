import type { AssetMovement, MovementDay } from "../../api/movementTypes";
import { cx } from "../../lib/cx";
import { staggerIndex } from "../../lib/motion";
import { diverging, sourceRows, type SourceRow } from "./movementDrawing";
import { changeText, READING_LABEL } from "./movementText";
import { ReadingLabel } from "./ReadingLabel";
import "./movement.css";

function spoken({ name, change, gap, reading }: SourceRow): string {
  const value = change === null ? (gap ?? "sem número") : changeText(change);
  return reading ? `${name}: ${value}, ${READING_LABEL[reading]}` : `${name}: ${value}`;
}

/**
 * O papel, o outro da mesma empresa, o setor e o mercado no dia: barras do zero,
 * na mesma escala. O papel na cor da mensagem; o resto é contexto.
 */
export function MovementSource({ movement, day }: Readonly<{ movement: AssetMovement; day: MovementDay }>) {
  const rows = sourceRows(movement, day);
  const scale = diverging(rows.map((row) => row.change));
  return (
    <figure className="source-bars">
      <figcaption className="sr-only">{rows.map(spoken).join(". ")}.</figcaption>
      {rows.map((row, index) => (
        <div key={row.id} className="source-bars__row" data-row={row.id} aria-hidden="true">
          <span className="source-bars__name">{row.name}</span>
          {row.change === null ? (
            <span className="source-bars__gap">{row.gap}</span>
          ) : (
            <>
              <span className="source-bars__track">
                <span
                  className={cx("source-bars__bar chart-grow-x", row.change < 0 && "chart-grow-x--end")}
                  style={{ left: `${scale.bar(row.change).left}%`, width: `${scale.bar(row.change).width}%`, ...staggerIndex(index) }}
                />
                <span className="source-bars__zero" style={{ left: `${scale.zero}%` }} />
              </span>
              <span className="source-bars__value">{changeText(row.change)}</span>
            </>
          )}
          {row.reading && <ReadingLabel reading={row.reading} className="source-bars__reading" />}
        </div>
      ))}
    </figure>
  );
}
