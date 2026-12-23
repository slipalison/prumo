import type { MovementDay } from "../../api/movementTypes";
import { staggerIndex } from "../../lib/motion";
import type { Money } from "../../lib/money";
import { ratioMax, ratioRows, ratioWidth, showsStrongMark, STRONG_VOLUME, type RatioRow } from "./movementDrawing";
import { timesText } from "./movementText";
import "./movement.css";

type RatioTrackProps = {
  ratio: number;
  max: number;
  /** A barra que diz a mensagem; as outras são contexto, em cinza. */
  focus?: boolean;
  /** O traço das 3 vezes, só na barra do volume. */
  strong?: boolean;
  index?: number;
};

/** Uma barra do zero num trilho à vista, com o tracejado em 1 vez: o normal do papel. */
export function RatioTrack({ ratio, max, focus = false, strong = false, index = 0 }: Readonly<RatioTrackProps>) {
  const bar = ratioWidth(ratio, max);
  return (
    <span className="ratio-track" data-focus={focus || undefined} aria-hidden="true">
      <span className="ratio-track__bar chart-grow-x" data-cut={bar.cut || undefined} style={{ width: `${bar.width}%`, ...staggerIndex(index) }} />
      <span className="ratio-track__normal" style={{ left: `${(1 / max) * 100}%` }} />
      {strong && <span className="ratio-track__strong" style={{ left: `${(STRONG_VOLUME / max) * 100}%` }} />}
    </span>
  );
}

/** O resumo para o leitor de tela: cada medida em vezes o normal, com o número. */
function summary(rows: readonly RatioRow[]): string {
  return rows.map(({ name, ratio, text }) => (ratio === null ? `${name}: ${text}` : `${name}: ${timesText(ratio)} o normal, ${text}`)).join(". ");
}

/**
 * Negócios, volume e títulos emitidos do pregão contra o normal do próprio
 * papel, num eixo só, em vezes. A barra que definiu a leitura leva a cor da
 * mensagem. Acima de 10 vezes ela é cortada, com o número escrito.
 */
export function RatioBars({ day, money }: Readonly<{ day: MovementDay; money: Money }>) {
  const rows = ratioRows(day, money);
  const strong = showsStrongMark(day);
  const max = ratioMax(
    rows.map((row) => row.ratio),
    strong,
  );
  return (
    <figure className="ratio-bars">
      <figcaption className="sr-only">{summary(rows)}.</figcaption>
      <p className="ratio-bars__axis" aria-hidden="true">
        <span className="ratio-bars__axis-name" style={{ ["--at" as string]: `${(1 / max) * 100}%` }}>
          1 vez = o normal dele
        </span>
      </p>
      {rows.map((row, index) => (
        <div key={row.id} className="ratio-bars__row" data-decided={row.decided || undefined} aria-hidden="true">
          <span className="ratio-bars__name">{row.name}</span>
          {/* Sem número, o motivo ocupa o lugar da barra: trilho vazio pareceria zero. */}
          {row.ratio === null ? (
            <span className="ratio-bars__gap">{row.text}</span>
          ) : (
            <>
              <RatioTrack ratio={row.ratio} max={max} focus={row.decided} strong={strong && row.id === "volume"} index={index} />
              <span className="ratio-bars__value">{row.text}</span>
            </>
          )}
          {strong && row.id === "volume" && (
            <span className="ratio-bars__strong">
              <span style={{ ["--at" as string]: `${(STRONG_VOLUME / max) * 100}%` }}>
                3 vezes: Euforia ou Pânico
              </span>
            </span>
          )}
        </div>
      ))}
    </figure>
  );
}
