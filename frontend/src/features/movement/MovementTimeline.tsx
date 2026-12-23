import type { AssetMovement, MovementDay } from "../../api/movementTypes";
import { Segmented, type SegmentedOption } from "../../components/Segmented";
import type { Money } from "../../lib/money";
import { useViewChoice } from "../../lib/viewChoice";
import { MovementBlock, type HeadingTag } from "./MovementBlock";
import { timelineSubtitle, timelineTitle, unusualDays, type TimelineMeasure } from "./movementStory";
import { changeText, READING_LABEL, shortDay } from "./movementText";
import { ReadingMark } from "./ReadingMark";
import { SessionsTable } from "./SessionsTable";
import { TimelineChart } from "./TimelineChart";
import "./movement.css";

type View = TimelineMeasure | "table";

const VIEWS: ReadonlyArray<SegmentedOption<View>> = [
  { id: "trades", label: "Negócios" },
  { id: "volume", label: "Volume" },
  { id: "issued", label: "Emitidas" },
  { id: "table", label: "Tabela" },
];
const VIEW_IDS = VIEWS.map((view) => view.id);

type MovementTimelineProps = {
  movement: AssetMovement;
  selected: string;
  onSelect: (session: string) => void;
  onWhy: () => void;
  today: string;
  money: Money;
  titleAs: HeadingTag;
};

/** Os dias fora do comum como botões, do mais novo ao mais velho: 60 colunas não dão alvo para o dedo. */
function UnusualDays({ days, selected, onSelect, today }: Readonly<{ days: readonly MovementDay[] } & Pick<MovementTimelineProps, "selected" | "onSelect" | "today">>) {
  if (days.length === 0) return null;
  return (
    <fieldset className="unusual-days" aria-label="Dias fora do comum">
      <span className="unusual-days__label" aria-hidden="true">
        Dias fora do comum
      </span>
      {days.toReversed().map((day) => (
        <button key={day.session} type="button" className="unusual-days__day" aria-pressed={day.session === selected} onClick={() => onSelect(day.session)}>
          <ReadingMark reading={day.reading} />
          <span>{shortDay(day.session, today)}</span> <b>{changeText(day.change_percent ?? 0)}</b> <span>{READING_LABEL[day.reading]}</span>
        </button>
      ))}
    </fieldset>
  );
}

/** Os 60 pregões do papel: quantos dias fora do comum houve, quando e de quantos negócios saiu cada um. */
export function MovementTimeline({ movement, selected, onSelect, onWhy, today, money, titleAs }: Readonly<MovementTimelineProps>) {
  const [view, setView] = useViewChoice<View>("movimento.linha", VIEW_IDS, "trades");
  const { days } = movement;
  const table = view === "table";
  return (
    <MovementBlock
      title={timelineTitle(days)}
      titleAs={titleAs}
      subtitle={table ? undefined : timelineSubtitle(movement, view, today)}
      className="movement-timeline"
      actions={<Segmented label="O que ver por pregão" options={VIEWS} value={view} onChange={setView} />}
    >
      {table ? (
        <SessionsTable days={days} symbol={movement.symbol} selected={selected} onSelect={onSelect} />
      ) : (
        <TimelineChart days={days} measure={view} selected={selected} onSelect={onSelect} onWhy={onWhy} today={today} money={money} />
      )}
      <UnusualDays days={unusualDays(days)} selected={selected} onSelect={onSelect} today={today} />
    </MovementBlock>
  );
}
