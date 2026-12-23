import type { MovementSession, SessionCount } from "../../api/movementTypes";
import { staggerIndex } from "../../lib/motion";
import { useWidth } from "../../lib/useElementSize";
import { sessionFrame } from "./movementDrawing";
import { SessionAxis } from "./SessionAxis";
import { sessionCount, sessionReadout, sessionsTitle, type GroupFilter } from "./pageStory";
import { useSessionPointer } from "./useSessionPointer";
import "./movement.css";
import "./movements.css";

const PLOT = { left: 52, right: 0, top: 6, half: 58, gap: 2, axis: 22 } as const;
const MIDDLE = PLOT.top + PLOT.half;
const BOTTOM = MIDDLE + PLOT.gap + PLOT.half;
const HEIGHT = BOTTOM + PLOT.axis;

type SessionsBarsProps = {
  sessions: readonly MovementSession[];
  filter: GroupFilter;
  selected: string;
  onSelect: (session: string) => void;
  today: string;
};

/** Metade de um par: as altas (para cima) ou as quedas (para baixo), com a parte de Euforia ou Pânico junto do eixo. */
function Half({ x, width, total, strong, unit, down = false }: Readonly<{ x: number; width: number; total: number; strong: number; unit: number; down?: boolean }>) {
  const full = total * unit;
  const part = strong * unit;
  const from = down ? MIDDLE + PLOT.gap : MIDDLE;
  return (
    <>
      <rect className="sessions-bars__rest" x={x} width={width} y={down ? from + part : from - full} height={full - part} />
      <rect className="sessions-bars__strong" x={x} width={width} y={down ? from : from - part} height={part} />
    </>
  );
}

/**
 * O termômetro do mercado com a régua dele mesmo: por pregão, as altas fora do
 * comum para cima e as quedas para baixo, com a parte de Euforia e de Pânico na
 * cor da mensagem. Tocar num pregão o escolhe para a página inteira.
 */
export function SessionsBars({ sessions, filter, selected, onSelect, today }: Readonly<SessionsBarsProps>) {
  const { ref, width } = useWidth(480);
  const frame = sessionFrame(sessions.length, width, PLOT.left, PLOT.right);
  const { pointed, plotProps } = useSessionPointer(sessions.length, PLOT.left, frame.slot, (index) => {
    const session = sessions[index];
    if (session) onSelect(session.session);
  });
  const counts: SessionCount[] = sessions.map((session) => sessionCount(session, filter));
  const top = Math.max(1, ...counts.map((count) => Math.max(count.unusual_up, count.unusual_down)));
  const unit = PLOT.half / top;
  const bar = Math.max(frame.slot * 0.7, 1.5);
  const chosen = sessions.findIndex((session) => session.session === selected);
  const active = pointed ?? chosen;
  const shown = sessions[active];
  return (
    <figure className="sessions-bars">
      <figcaption className="sr-only">
        {sessionsTitle(sessions, filter, selected)}. {shown ? sessionReadout(shown, filter, today) : ""}.
      </figcaption>
      <div ref={ref} className="sessions-bars__plot" {...plotProps}>
        <svg width="100%" height={HEIGHT} viewBox={`0 0 ${width} ${HEIGHT}`} aria-hidden="true">
          <text className="timeline__name" x={0} y={MIDDLE - PLOT.half / 2} dy="0.32em">
            Altas
          </text>
          <text className="timeline__name" x={0} y={MIDDLE + PLOT.gap + PLOT.half / 2} dy="0.32em">
            Quedas
          </text>
          {chosen >= 0 && <rect className="sessions-bars__chosen" x={frame.center(chosen) - frame.slot / 2 - 1} width={frame.slot + 2} y={PLOT.top - 2} height={BOTTOM - PLOT.top + 6} rx={2} />}
          <line className="timeline__grid" x1={PLOT.left} x2={width} y1={MIDDLE + PLOT.gap / 2} y2={MIDDLE + PLOT.gap / 2} />
          {sessions.map((session, index) => {
            const count = counts[index];
            if (!count) return null;
            const x = frame.center(index) - bar / 2;
            return (
              <g key={session.session} className="sessions-bars__pair" data-active={active === index || undefined}>
                <g className="chart-grow-y" style={staggerIndex(Math.floor(index / 8))}>
                  <Half x={x} width={bar} total={count.unusual_up} strong={count.euphoria} unit={unit} />
                </g>
                <g className="chart-grow-y chart-grow-y--down" style={staggerIndex(Math.floor(index / 8))}>
                  <Half x={x} width={bar} total={count.unusual_down} strong={count.panic} unit={unit} down />
                </g>
              </g>
            );
          })}
          <SessionAxis sessions={sessions.map((session) => session.session)} frame={frame} chosen={chosen} y={BOTTOM + 17} today={today} />
        </svg>
      </div>
      <p className="sessions-bars__readout">{shown ? sessionReadout(shown, filter, today) : ""}</p>
    </figure>
  );
}
