import type { MovementDay } from "../../api/movementTypes";
import { niceScale } from "../../lib/chartScale";
import { formatSignedPercent } from "../../lib/format";
import { staggerIndex } from "../../lib/motion";
import type { Money } from "../../lib/money";
import { useWidth } from "../../lib/useElementSize";
import { accumulated, linePath, measured, measureTop, stepPath, type Measured, sessionFrame, type SessionFrame } from "./movementDrawing";
import { sessionReadout, timelineSummary, type TimelineMeasure } from "./movementStory";
import { countText, isUnusual, issuedText, shortDay } from "./movementText";
import { ReadingGlyph } from "./ReadingMark";
import { SessionAxis } from "./SessionAxis";
import { useSessionPointer } from "./useSessionPointer";
import "./movement.css";

/** As alturas do desenho, em px: a variação em cima, a medida embaixo, as datas no pé. */
const PLOT = { gutter: 46, right: 8, top: 24, line: 132, gap: 40, bars: 76, dates: 24 } as const;
const BARS_TOP = PLOT.top + PLOT.line + PLOT.gap;
const BARS_BASE = BARS_TOP + PLOT.bars;
const HEIGHT = BARS_BASE + PLOT.dates;

const MARK = 15;

const MEASURE_NAME: Record<TimelineMeasure, string> = { trades: "Negócios por pregão", volume: "Volume por pregão", issued: "Parte dos títulos emitidos por pregão" };

function axisText(value: number, measure: TimelineMeasure, money: Money): string {
  if (measure === "volume") return money.axis(value);
  return measure === "issued" ? issuedText(value) : countText(value);
}

type TimelineChartProps = {
  days: readonly MovementDay[];
  measure: TimelineMeasure;
  /** O pregão escolhido na seção. */
  selected: string;
  onSelect: (session: string) => void;
  /** Sobe até a resposta do pregão escolhido, no alto da seção. */
  onWhy: () => void;
  today: string;
  money: Money;
};

/** A variação acumulada, com o desenho da leitura nos dias fora do comum. */
function PriceLine({ days, frame }: Readonly<{ days: readonly MovementDay[]; frame: SessionFrame }>) {
  const values = accumulated(days);
  const scale = niceScale(
    values.filter((v): v is number => v !== null),
    { includeZero: true, count: 3 },
  );
  const y = (value: number) => PLOT.top + PLOT.line * (1 - (value - scale.min) / (scale.max - scale.min));
  const points = values.map((value, index) => (value === null ? null : { x: frame.center(index), y: y(value) }));
  const marked = days.flatMap((day, index) => {
    const point = points[index];
    return point && isUnusual(day.reading) ? [{ day, point }] : [];
  });
  return (
    <>
      {scale.ticks.map((tick) => (
        <g key={tick}>
          <line className="timeline__grid" data-zero={tick === 0 || undefined} x1={PLOT.gutter} x2={frame.width - PLOT.right} y1={y(tick)} y2={y(tick)} />
          <text className="timeline__tick" x={PLOT.gutter - 8} y={y(tick)} dy="0.32em" textAnchor="end">
            {tick === 0 ? "0%" : formatSignedPercent(tick, 0)}
          </text>
        </g>
      ))}
      <path className="timeline__line chart-draw" d={linePath(points)} />
      {marked.map(({ day, point }, index) => (
        <g key={day.session} className="timeline__mark chart-pop" style={staggerIndex(index + 4)}>
          <circle className="timeline__halo" cx={point.x} cy={point.y} r={MARK * 0.62} />
          <svg x={point.x - MARK / 2} y={point.y - MARK / 2} width={MARK} height={MARK} viewBox="0 0 24 24">
            <ReadingGlyph reading={day.reading} />
          </svg>
        </g>
      ))}
    </>
  );
}

type BarsProps = Readonly<{ days: readonly MovementDay[]; items: readonly Measured[]; frame: SessionFrame; active: number | null; topText: string }>;

/** A medida de baixo: uma barra por pregão e o normal de cada dia, tracejado. */
function MeasureBars({ days, items, frame, active, topText }: BarsProps) {
  const top = measureTop(items);
  const y = (value: number) => BARS_BASE - (Math.min(value, top) / top) * PLOT.bars;
  const wide = Math.max(1, frame.slot * 0.68);
  return (
    <>
      <line className="timeline__grid" x1={PLOT.gutter} x2={frame.width - PLOT.right} y1={BARS_TOP} y2={BARS_TOP} />
      <text className="timeline__tick" x={frame.width - PLOT.right} y={BARS_TOP - 6} textAnchor="end">
        {topText}
      </text>
      {items.map(({ value }, index) => {
        const day = days[index];
        if (!day || value === null || value <= 0) return null;
        const height = Math.max(BARS_BASE - y(value), 1);
        return (
          <g key={day.session}>
            <rect
              className="timeline__bar chart-grow-y"
              data-unusual={isUnusual(day.reading) || undefined}
              data-active={active === index || undefined}
              x={frame.center(index) - wide / 2}
              y={BARS_BASE - height}
              width={wide}
              height={height}
              rx={Math.min(1.5, wide / 3)}
            />
            {value > top && <path className="timeline__cut" d={`M${frame.center(index) - wide / 2 - 1.5} ${BARS_TOP + 9}l${wide + 3} -4`} />}
          </g>
        );
      })}
      <line className="timeline__grid" data-zero x1={PLOT.gutter} x2={frame.width - PLOT.right} y1={BARS_BASE} y2={BARS_BASE} />
      <path
        className="timeline__normal chart-fade"
        style={staggerIndex(6)}
        d={stepPath(
          items.map((item) => item.normal),
          frame.slot,
          PLOT.gutter,
          y,
        )}
      />
    </>
  );
}

/**
 * Os 60 pregões em dois desenhos com o mesmo eixo de datas, um sobre o outro e
 * nunca com eixo duplo: a variação acumulada, com a leitura nos dias fora do
 * comum, e a medida escolhida contra o normal de cada dia. Apontar um pregão o
 * lê na linha de baixo; tocar nele o escolhe. No teclado, quem escolhe é o
 * seletor de pregão e os botões dos dias fora do comum.
 */
export function TimelineChart({ days, measure, selected, onSelect, onWhy, today, money }: Readonly<TimelineChartProps>) {
  const { ref, width } = useWidth(640);
  const frame = sessionFrame(days.length, width, PLOT.gutter, PLOT.right);
  const { pointed, plotProps } = useSessionPointer(days.length, PLOT.gutter, frame.slot, (index) => {
    const day = days[index];
    if (day) onSelect(day.session);
  });
  const chosen = days.findIndex((day) => day.session === selected);
  const active = pointed ?? (chosen < 0 ? null : chosen);
  const shown = active === null ? undefined : days[active];
  const items = days.map((day) => measured(day, measure));
  return (
    <figure className="timeline">
      <figcaption className="sr-only">{timelineSummary(days, today)}.</figcaption>
      <div ref={ref} className="timeline__plot" {...plotProps}>
        <svg width="100%" height={HEIGHT} viewBox={`0 0 ${width} ${HEIGHT}`} aria-hidden="true">
          <text className="timeline__name" x={0} y={12}>
            Variação acumulada
          </text>
          <text className="timeline__name" x={0} y={BARS_TOP - 6}>
            {MEASURE_NAME[measure]}
          </text>
          {chosen >= 0 && <line className="timeline__chosen" x1={frame.center(chosen)} x2={frame.center(chosen)} y1={PLOT.top} y2={BARS_BASE + 4} />}
          {pointed !== null && pointed !== chosen && <line className="timeline__pointed" x1={frame.center(pointed)} x2={frame.center(pointed)} y1={PLOT.top} y2={BARS_BASE} />}
          <MeasureBars days={days} items={items} frame={frame} active={active} topText={axisText(measureTop(items), measure, money)} />
          <PriceLine days={days} frame={frame} />
          <SessionAxis sessions={days.map((day) => day.session)} frame={frame} chosen={chosen} y={BARS_BASE + 17} today={today} />
        </svg>
      </div>
      <div className="timeline__foot">
        <p className="timeline__readout">
          {shown ? sessionReadout(shown, measure, today, money) : ""}
        </p>
        <button type="button" className="link-btn timeline__why" onClick={onWhy}>
          Ver o porquê de {shortDay(selected, today)}
        </button>
      </div>
    </figure>
  );
}
