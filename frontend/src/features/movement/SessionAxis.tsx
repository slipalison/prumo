import { dateTicks, type SessionFrame } from "./movementDrawing";
import { shortDay } from "./movementText";
import "./movement.css";

/** Quanto espaço uma data pede: a vizinha que encosta na escolhida sai. */
const DATE_ROOM = 44;

function anchorOf(x: number, { left, width }: SessionFrame): "start" | "middle" | "end" {
  if (x - DATE_ROOM / 2 < left) return "start";
  return x + DATE_ROOM / 2 > width ? "end" : "middle";
}

type SessionAxisProps = { sessions: readonly string[]; frame: SessionFrame; /** O pregão escolhido; −1, nenhum. */ chosen: number; y: number; today: string };

/** As datas no pé do desenho; a do pregão escolhido está sempre lá, na tinta cheia. */
export function SessionAxis({ sessions, frame, chosen, y, today }: Readonly<SessionAxisProps>) {
  const near = (index: number) => Math.abs(frame.center(index) - frame.center(chosen)) < DATE_ROOM;
  const ticks = dateTicks(sessions.length, frame.width - frame.left - frame.right).filter((index) => chosen < 0 || index === chosen || !near(index));
  const all = chosen < 0 || ticks.includes(chosen) ? ticks : [...ticks, chosen];
  return (
    <>
      {all.map((index) => (
        <text key={index} className="timeline__date" data-chosen={index === chosen || undefined} x={frame.center(index)} y={y} textAnchor={anchorOf(frame.center(index), frame)}>
          {shortDay(sessions[index] ?? "", today)}
        </text>
      ))}
    </>
  );
}
