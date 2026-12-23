import type { MovementSession, SessionCount } from "../../api/movementTypes";
import { staggerIndex } from "../../lib/motion";
import { useElementSize } from "../../lib/useElementSize";
import { placeCounts, sessionBar, sessionFrame, sessionsTop, type CountMark, type CountPlace, type SessionFrame } from "./movementDrawing";
import { SessionAxis } from "./SessionAxis";
import { countText } from "./movementText";
import { sessionCount, sessionReadout, sessionsTitle, type GroupFilter } from "./pageStory";
import { useSessionPointer } from "./useSessionPointer";
import "./movement.css";
import "./movements.css";

/** `lane` é a faixa de um número na ponta das barras cortadas; uma de cada lado está sempre guardada. */
const PLOT = { left: 52, right: 0, gap: 2, axis: 24, lane: 14 } as const;
/** O desenho sem a sobra do cartão; com ela, ele cresce até onde o CSS deixa. */
const SMALLEST = { width: 480, height: 220 } as const;
/** A largura de um algarismo do número escrito na barra. */
const DIGIT = 7;

type Side = "up" | "down";
type SideCount = { total: number; strong: number };

const sideOf = (count: SessionCount, side: Side): SideCount => (side === "up" ? { total: count.unusual_up, strong: count.euphoria } : { total: count.unusual_down, strong: count.panic });

/** O número de cada barra cortada de um lado, no lugar dele. */
function countsOf(counts: readonly SideCount[], top: number, frame: SessionFrame): CountPlace[] {
  const marks = counts.flatMap(({ total }, index): CountMark[] => (total > top ? [{ id: String(index), x: frame.center(index), value: total, width: countText(total).length * DIGIT }] : []));
  return placeCounts(frame.width, marks);
}

const lanesOf = (places: readonly CountPlace[]) => Math.max(1, ...places.map((place) => place.lane + 1));

type SessionsBarsProps = {
  sessions: readonly MovementSession[];
  filter: GroupFilter;
  selected: string;
  onSelect: (session: string) => void;
  today: string;
};

type HalfProps = Readonly<{
  side: Side;
  count: SideCount;
  /** O teto da escala, em papéis, e quanto ele mede. */
  top: number;
  half: number;
  /** De onde a barra sai. */
  from: number;
  x: number;
  width: number;
  place: CountPlace | undefined;
}>;

/** Metade de um par: as altas (para cima) ou as quedas (para baixo), com a parte de Euforia ou Pânico junto do eixo. */
function Half({ side, count, top, half, from, x, width, place }: HalfProps) {
  const { full, strong, cut } = sessionBar(count.total, count.strong, top);
  const sign = side === "up" ? -1 : 1;
  const at = (part: number) => from + sign * part * half;
  const box = (start: number, end: number) => ({ x, width, y: Math.min(at(start), at(end)), height: Math.abs(at(end) - at(start)) });
  return (
    <>
      <g className={side === "up" ? "chart-grow-y" : "chart-grow-y chart-grow-y--down"}>
        <rect className="sessions-bars__rest" {...box(strong, full)} />
        <rect className="sessions-bars__strong" {...box(0, strong)} />
        {cut && <path className="timeline__cut" d={`M${x - 1.5} ${at(1) - sign * 9 + 2}l${width + 3} -4`} />}
      </g>
      {place && <CutCount place={place} total={count.total} x={x + width / 2} end={at(1)} sign={sign} />}
    </>
  );
}

/** O número da barra cortada, na ponta dela; na faixa de cima, com o fio que o liga à barra. */
function CutCount({ place, total, x, end, sign }: Readonly<{ place: CountPlace; total: number; x: number; end: number; sign: 1 | -1 }>) {
  const near = end + sign * (3 + place.lane * PLOT.lane);
  return (
    <g className="chart-fade" style={staggerIndex(8)}>
      {place.lane > 0 && <line className="sessions-bars__leader" x1={x} x2={x} y1={end + sign * 2} y2={near} />}
      <text className="sessions-bars__count" x={place.left} y={sign < 0 ? near - 1 : near + 9}>
        {countText(total)}
      </text>
    </g>
  );
}

/**
 * O termômetro do mercado com a régua dele mesmo: por pregão, as altas fora do
 * comum para cima e as quedas para baixo, com a parte de Euforia e de Pânico na
 * cor da mensagem. A escala é a dos dias comuns: o dia muito acima deles tem a
 * barra cortada e o número escrito. Tocar num pregão o escolhe para a página
 * inteira.
 */
export function SessionsBars({ sessions, filter, selected, onSelect, today }: Readonly<SessionsBarsProps>) {
  const { ref, width, height } = useElementSize(SMALLEST);
  const frame = sessionFrame(sessions.length, width, PLOT.left, PLOT.right);
  const { pointed, plotProps } = useSessionPointer(sessions.length, PLOT.left, frame.slot, (index) => {
    const session = sessions[index];
    if (session) onSelect(session.session);
  });
  const counts = sessions.map((session) => sessionCount(session, filter));
  const top = sessionsTop(counts.map((count) => Math.max(count.unusual_up, count.unusual_down)));
  const ups = countsOf(counts.map((count) => sideOf(count, "up")), top, frame);
  const downs = countsOf(counts.map((count) => sideOf(count, "down")), top, frame);
  const above = lanesOf(ups) * PLOT.lane;
  const below = lanesOf(downs) * PLOT.lane;
  const half = (height - PLOT.axis - PLOT.gap - above - below) / 2;
  const middle = above + half;
  const bottom = middle + PLOT.gap + half;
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
        <svg width="100%" height={height} viewBox={`0 0 ${width} ${height}`} aria-hidden="true">
          <text className="timeline__name" x={0} y={middle - half / 2} dy="0.32em">
            Altas
          </text>
          <text className="timeline__name" x={0} y={bottom - half / 2} dy="0.32em">
            Quedas
          </text>
          {chosen >= 0 && <rect className="sessions-bars__chosen" x={frame.center(chosen) - frame.slot / 2 - 1} width={frame.slot + 2} y={above - 2} height={bottom - above + 4} rx={2} />}
          <line className="timeline__grid" x1={PLOT.left} x2={width} y1={middle + PLOT.gap / 2} y2={middle + PLOT.gap / 2} />
          {sessions.map((session, index) => {
            const count = counts[index];
            if (!count) return null;
            const id = String(index);
            const common = { top, half, x: frame.center(index) - bar / 2, width: bar };
            return (
              <g key={session.session} className="sessions-bars__pair" data-active={active === index || undefined} style={staggerIndex(Math.floor(index / 8))}>
                <Half side="up" count={sideOf(count, "up")} from={middle} place={ups.find((place) => place.id === id)} {...common} />
                <Half side="down" count={sideOf(count, "down")} from={middle + PLOT.gap} place={downs.find((place) => place.id === id)} {...common} />
              </g>
            );
          })}
          <SessionAxis sessions={sessions.map((session) => session.session)} frame={frame} chosen={chosen} y={height - 7} today={today} />
        </svg>
      </div>
      <p className="sessions-bars__readout">{shown ? sessionReadout(shown, filter, today) : ""}</p>
    </figure>
  );
}
