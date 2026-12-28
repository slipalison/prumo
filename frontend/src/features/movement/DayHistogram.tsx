import type { MovementGroupSummary, MovementRow } from "../../api/movementTypes";
import { TermText } from "../../components/TermText";
import { TipText } from "../../components/TipText";
import { PART_BREAK } from "../../lib/format";
import { staggerIndex } from "../../lib/motion";
import { useWidth } from "../../lib/useElementSize";
import { useScrub } from "../contributions/useScrub";
import { BIN_EDGE, binReadout, type DayBin } from "./movementDrawing";
import { TIP } from "./movementText";
import { dayDetail, dayTitle, directionCounts, MIDDLE_VOLUME, strongText } from "./pageStory";
import "./movement.css";
import "./movements.css";

const PLOT = { left: 0, right: 0, top: 18, bars: 84, axis: 20 } as const;
const BASE = PLOT.top + PLOT.bars;
const HEIGHT = BASE + PLOT.axis;
/** De quanto em diante o número cabe em cima de toda coluna; abaixo disso, só na mais alta. */
const ROOM_FOR_COUNT = 21;

/** As divisões escritas no eixo, em colunas: o ponto é a coluna vezes o passo. */
const DIVISIONS = [-BIN_EDGE, -5, 5, BIN_EDGE] as const;

/** A beira de coluna em que cada divisão cai: a do meio é de quem fechou no mesmo preço. */
const edgeOf = (column: number) => (column < 0 ? BIN_EDGE + 1 + column : BIN_EDGE + 2 + column);

/** O que o grupo fez, embaixo do desenho; o termo do volume só leva a marca onde o painel a pede. */
function Detail({ summary, marksVolume }: Readonly<{ summary: MovementGroupSummary; marksVolume: boolean }>) {
  const detail = dayDetail(summary);
  const strong = strongText(summary);
  return (
    <>
      <TermText text={detail} marks={marksVolume ? [MIDDLE_VOLUME] : []} />
      {strong && (
        <>
          {detail && PART_BREAK}
          <TipText text={strong} label={TIP.strong.label}>
            {TIP.strong.text}
          </TipText>
        </>
      )}
    </>
  );
}

type DayHistogramProps = {
  summary: MovementGroupSummary;
  /** Os papéis do grupo no pregão. */
  rows: readonly MovementRow[];
  bins: readonly DayBin[];
  /** De quantos em quantos pontos as colunas andam: o mesmo nos dois grupos. */
  step: number;
  /** A coluna mais alta entre os grupos: os dois desenhos têm a mesma escala. */
  top: number;
  /** O termo do volume é marcado neste desenho: uma vez por painel. */
  marksVolume: boolean;
};

/**
 * Como o grupo andou no pregão: quantos papéis em cada passo de variação, com
 * os fora do comum na cor da mensagem, empilhados sobre o resto. O passo é de 1
 * ponto e alarga no dia em que muita gente passa de 10%.
 */
export function DayHistogram({ summary, rows, bins, step, top, marksVolume }: Readonly<DayHistogramProps>) {
  const { ref, width } = useWidth(480);
  const { active, plotProps, scrubProps } = useScrub(bins.length, (ratio) => Math.floor(ratio * bins.length));
  const slot = (width - PLOT.left - PLOT.right) / bins.length;
  const bar = Math.max(slot * 0.84, 2);
  const size = (count: number) => (count / Math.max(top, 1)) * PLOT.bars;
  const tallest = bins.reduce((best, bin, index) => (bin.total > (bins[best]?.total ?? 0) ? index : best), 0);
  const title = dayTitle(summary.group, directionCounts(rows));
  const pointed = active === null ? undefined : bins[active];
  const spoken = bins.filter((bin) => bin.total > 0).map((bin) => binReadout(bin, step));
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
            {DIVISIONS.map((column) => {
              const x = PLOT.left + slot * edgeOf(column);
              return (
                <g key={column}>
                  <line className="timeline__grid" data-zero x1={x} x2={x} y1={BASE} y2={BASE + 4} />
                  <text className="timeline__tick" x={x} y={BASE + 16} textAnchor="middle">
                    {column < 0 ? "−" : "+"}
                    {Math.abs(column) * step}%
                  </text>
                </g>
              );
            })}
            <text className="timeline__tick" x={PLOT.left + slot * (BIN_EDGE + 1.5)} y={BASE + 16} textAnchor="middle">
              igual
            </text>
          </svg>
          <input type="range" {...scrubProps} aria-label={`Percorrer as variações: ${title}`} aria-valuetext={pointed && binReadout(pointed, step)} />
        </div>
      </figure>
      {/* O detalhe continua no lugar, sem tinta, enquanto a coluna apontada fala por cima dele: o que vem embaixo não anda. */}
      <div className="day-histogram__detail">
        <p className="day-histogram__text" data-away={pointed ? "" : undefined}>
          <Detail summary={summary} marksVolume={marksVolume} />
        </p>
        {pointed && <p className="day-histogram__readout">{binReadout(pointed, step)}</p>}
      </div>
    </section>
  );
}
