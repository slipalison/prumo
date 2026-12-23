import type { MovementGroupSummary, MovementRow } from "../../api/movementTypes";
import { InfoTip } from "../../components/InfoTip";
import { plural } from "../../lib/format";
import { staggerIndex } from "../../lib/motion";
import { useWidth } from "../../lib/useElementSize";
import { useScrub } from "../contributions/useScrub";
import { BIN_EDGE, binText, type DayBin } from "./movementDrawing";
import { countText, TIP } from "./movementText";
import { dayDetail, dayTitle, directionCounts, strongText } from "./pageStory";
import "./movement.css";
import "./movements.css";

const PLOT = { left: 0, right: 0, top: 18, bars: 84, axis: 20 } as const;
const BASE = PLOT.top + PLOT.bars;
const HEIGHT = BASE + PLOT.axis;
/** De quanto em diante o número cabe em cima de toda coluna; abaixo disso, só na mais alta. */
const ROOM_FOR_COUNT = 21;

/** As divisões escritas no eixo, em pontos. */
const DIVISIONS = [-BIN_EDGE, -5, 5, BIN_EDGE] as const;

/** A beira de coluna em que cada divisão cai: a do meio é de quem fechou no mesmo preço. */
const edgeOf = (point: number) => (point < 0 ? BIN_EDGE + 1 + point : BIN_EDGE + 2 + point);

function readout(bin: DayBin): string {
  const papers = `${countText(bin.total)} ${plural(bin.total, ["papel", "papéis"])} ${binText(bin.at)}`;
  return bin.unusual === 0 ? papers : `${papers}; ${countText(bin.unusual)} fora do comum`;
}

type DayHistogramProps = {
  summary: MovementGroupSummary;
  /** Os papéis do grupo no pregão. */
  rows: readonly MovementRow[];
  bins: readonly DayBin[];
  /** A coluna mais alta entre os grupos: os dois desenhos têm a mesma escala. */
  top: number;
};

/**
 * Como o grupo andou no pregão, de 1 em 1 ponto: quantos papéis em cada passo,
 * com os fora do comum na cor da mensagem, empilhados sobre o resto.
 */
export function DayHistogram({ summary, rows, bins, top }: Readonly<DayHistogramProps>) {
  const { ref, width } = useWidth(480);
  const { active, plotProps, scrubProps } = useScrub(bins.length, (ratio) => Math.floor(ratio * bins.length));
  const slot = (width - PLOT.left - PLOT.right) / bins.length;
  const bar = Math.max(slot * 0.84, 2);
  const size = (count: number) => (count / Math.max(top, 1)) * PLOT.bars;
  const tallest = bins.reduce((best, bin, index) => (bin.total > (bins[best]?.total ?? 0) ? index : best), 0);
  const title = dayTitle(summary.group, directionCounts(rows));
  const strong = strongText(summary);
  const pointed = active === null ? undefined : bins[active];
  const spoken = bins.filter((bin) => bin.total > 0).map(readout);
  return (
    <section className="day-histogram" aria-label={title}>
      <h3 className="day-histogram__title">{title}</h3>
      <figure>
        <figcaption className="sr-only">{spoken.join(". ")}.</figcaption>
        <div ref={ref} className="day-histogram__plot" {...plotProps}>
          <svg width="100%" height={HEIGHT} viewBox={`0 0 ${width} ${HEIGHT}`} aria-hidden="true">
            {bins.map((bin, index) => {
              const x = PLOT.left + slot * index + (slot - bar) / 2;
              const common = size(bin.common);
              const unusual = size(bin.unusual);
              const labelled = bin.total > 0 && (slot >= ROOM_FOR_COUNT || index === tallest);
              return (
                <g key={bin.at} className="day-histogram__column" data-active={active === index || undefined} data-dim={(active !== null && active !== index) || undefined}>
                  <g className="chart-grow-y" style={staggerIndex(Math.abs(bin.at))}>
                    {bin.common > 0 && <rect className="day-histogram__common" x={x} y={BASE - common} width={bar} height={common} />}
                    {bin.unusual > 0 && <rect className="day-histogram__unusual" x={x} y={BASE - common - Math.max(unusual, 1.5)} width={bar} height={Math.max(unusual, 1.5)} />}
                  </g>
                  {labelled && (
                    <text className="day-histogram__count chart-fade" x={x + bar / 2} y={BASE - common - unusual - 5} textAnchor="middle" style={staggerIndex(6)}>
                      {bin.total}
                    </text>
                  )}
                </g>
              );
            })}
            <line className="timeline__grid" data-zero x1={0} x2={width} y1={BASE} y2={BASE} />
            {DIVISIONS.map((point) => {
              const x = PLOT.left + slot * edgeOf(point);
              return (
                <g key={point}>
                  <line className="timeline__grid" data-zero x1={x} x2={x} y1={BASE} y2={BASE + 4} />
                  <text className="timeline__tick" x={x} y={BASE + 16} textAnchor="middle">
                    {point < 0 ? "−" : "+"}
                    {Math.abs(point)}%
                  </text>
                </g>
              );
            })}
            <text className="timeline__tick" x={PLOT.left + slot * (BIN_EDGE + 1.5)} y={BASE + 16} textAnchor="middle">
              igual
            </text>
          </svg>
          <input type="range" {...scrubProps} aria-label={`Percorrer as variações: ${title}`} aria-valuetext={pointed ? readout(pointed) : undefined} />
        </div>
      </figure>
      <p className="day-histogram__detail">
        {pointed ? (
          <span className="day-histogram__readout">{readout(pointed)}</span>
        ) : (
          <>
            {dayDetail(summary)}
            {strong && (
              <>
                {" "}
                · {strong}
                <InfoTip label={TIP.strong.label}>{TIP.strong.text}</InfoTip>
              </>
            )}
          </>
        )}
      </p>
    </section>
  );
}
