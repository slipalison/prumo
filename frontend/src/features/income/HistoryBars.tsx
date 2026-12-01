import { motion } from "motion/react";
import { useId } from "react";
import type { HistoryBucket, HistoryInterval } from "../../api/incomeHistoryTypes";
import { ChartTooltip, type ChartTooltipRow } from "../../components/chart/ChartTooltip";
import { cx } from "../../lib/cx";
import { niceScale } from "../../lib/chartScale";
import { bucketLong, bucketShort, labelStep, segmentsOf, type Segment, type Series } from "../../lib/incomeHistory";
import type { Money } from "../../lib/money";
import { chartGrow } from "../../lib/motion";
import { useEntrance } from "../../lib/useEntrance";
import { useMoney } from "../../lib/privacy";
import { useWidth } from "../../lib/useElementSize";
import { inWindow, type Bracket, type HistoryStory } from "./incomeStory";
import { barAnchor, useBarPointer } from "./useBarPointer";

type HistoryBarsProps = {
  buckets: HistoryBucket[];
  series: Series[];
  interval: HistoryInterval;
  /** O nome do gráfico, que a tabela escondida repete na legenda dela. */
  caption: string;
  /** A conclusão do painel: o resumo do leitor de tela começa por ela; os intervalos dourados e as somas das janelas vêm dela. */
  story: HistoryStory;
};

const FALLBACK_WIDTH = 640;
const HEIGHT = 220;
const NARROW = 420;
const NARROW_HEIGHT = 176;
const LEFT = 56;
const RIGHT = 8;
const TOP = 10;
/** O espaço das duas janelas que o título compara, acima das barras. */
const BRACKET_SPACE = 26;
const BOTTOM = 26;
const MAX_BAR = 48;
/** A chave das janelas chega quando as barras terminam de crescer. */
const LATE = { animationDelay: "var(--chart-dur-grow)" };
/** O vão de superfície entre duas partes empilhadas. */
const GAP = 2;
/** Uma parte nunca some de vez: o menor desenho visível. */
const MIN_PART = 1;
/** A partir desta largura, a janela leva o nome ("Últimos 12 meses: R$ 4,6 mil"); abaixo, só a soma. */
const LONG_LABEL = 200;
/** Abaixo desta largura, a janela não leva texto (o título e a legenda dizem). */
const MIN_LABEL = 64;

type Piece = { key: string; color: string; colorIndex: number; upcoming: boolean; y: number; height: number };

/**
 * As partes de uma barra de baixo para cima: em cada grupo, o recebido e depois
 * o a receber, com um vão de superfície entre duas partes. O recebido de um
 * intervalo que o título compara (`focus`) é dourado.
 */
function stack(segments: Segment[], series: Series[], scale: (value: number) => number, baseY: number, focus: boolean): Piece[] {
  const pieces: Piece[] = [];
  let top = baseY;
  for (const segment of segments) {
    const colorIndex = series.indexOf(segment.series);
    for (const [upcoming, value] of [
      [false, segment.received],
      [true, segment.upcoming],
    ] as const) {
      if (value <= 0) continue;
      const full = Math.max(scale(value), MIN_PART + GAP);
      top -= full;
      pieces.push({
        key: `${segment.series.key}-${upcoming ? "upcoming" : "received"}`,
        color: focus && !upcoming ? "var(--series-focus)" : segment.series.color,
        colorIndex,
        upcoming,
        y: top + GAP,
        height: full - GAP,
      });
    }
  }
  return pieces;
}

/** "Dezembro de 2025", "4º trimestre de 2026": o título do balão. */
function bucketTitle(start: string, interval: HistoryInterval): string {
  const text = bucketLong(start, interval);
  return text.charAt(0).toUpperCase() + text.slice(1);
}

/**
 * As linhas do balão de um intervalo: no total, o recebido (dourado na janela
 * que o título compara) e o a receber; agrupado, cada parte com a cor dela, o
 * a receber e o total.
 */
function tooltipRows(bucket: HistoryBucket, series: Series[], focus: boolean, money: Money): ChartTooltipRow[] {
  const segments = segmentsOf(bucket, series);
  const rows: ChartTooltipRow[] =
    segments.length > 1
      ? segments.map((s) => ({ key: s.series.key, label: s.series.label, value: money.brl(s.received + s.upcoming), color: s.series.color }))
      : [{ key: "received", label: "Recebido", value: money.brl(bucket.received), color: focus ? "var(--series-focus)" : segments[0]?.series.color, active: true }];
  if (bucket.upcoming > 0) {
    rows.push({ key: "upcoming", label: "A receber", value: money.brl(bucket.upcoming), color: "var(--series-context)", dash: "3 3" });
  }
  if (segments.length > 1) {
    rows.push({ key: "total", label: "Total", value: money.brl(bucket.received + bucket.upcoming), active: true });
  }
  return rows;
}

type BracketMarkProps = { bracket: Bracket; buckets: HistoryBucket[]; slot: number; recent: boolean; money: Money };

/** A chave sobre uma janela, com a soma do recebido nela. Só para quem vê: o título e a tabela dizem o mesmo. */
function BracketMark({ bracket, buckets, slot, recent, money }: Readonly<BracketMarkProps>) {
  const inside = buckets.flatMap((b, index) => (inWindow(b.start, bracket) ? [index] : []));
  const first = inside[0];
  const last = inside.at(-1);
  if (first === undefined || last === undefined) return null;
  const x1 = LEFT + slot * first + 2;
  const x2 = LEFT + slot * (last + 1) - 2;
  const width = x2 - x1;
  const y = TOP + 18;
  const value = money.compact(bracket.total);
  let text: string | null = null;
  if (width >= LONG_LABEL) text = `${bracket.label}: ${value}`;
  else if (width >= MIN_LABEL) text = value;
  return (
    <g className={cx("history-bars__window", "chart-fade", recent && "is-recent")} style={LATE} aria-hidden="true">
      <path d={`M${x1} ${y + 5}V${y}H${x2}V${y + 5}`} className="history-bars__window-line" />
      {text && (
        <text x={(x1 + x2) / 2} y={y - 5} textAnchor="middle" className="history-bars__window-label">
          {text}
        </text>
      )}
    </g>
  );
}

/**
 * Barras empilhadas do histórico: uma parte por grupo, de baixo para cima na
 * ordem da legenda (a do histórico inteiro), e dentro de cada parte o recebido
 * cheio e o a receber listrado na mesma cor. No total, as barras são cinza e o
 * recebido da janela que o título compara é dourado, com a soma de cada janela
 * escrita numa chave sobre ela. A cor nunca é a única pista: a legenda dá o
 * nome e o total de cada grupo, o balão de cada barra lista as partes e uma
 * tabela escondida traz todos os números para o leitor de tela.
 */
export function HistoryBars({ buckets, series, interval, caption, story }: Readonly<HistoryBarsProps>) {
  const patternBase = useId();
  const enter = useEntrance();
  const money = useMoney();
  const { ref, width } = useWidth(FALLBACK_WIDTH);
  const plotW = Math.max(width - LEFT - RIGHT, 1);
  // A chave das janelas sai da altura das barras: o gráfico tem a mesma altura com ou sem ela.
  const height = width < NARROW ? NARROW_HEIGHT : HEIGHT;
  const top = story.brackets ? TOP + BRACKET_SPACE : TOP;
  const plotH = height - top - BOTTOM;
  const baseY = top + plotH;
  const scaleOf = niceScale(
    buckets.map((b) => b.received + b.upcoming),
    { includeZero: true, count: 3 },
  );
  const ceiling = scaleOf.max || 1;
  const slot = plotW / Math.max(buckets.length, 1);
  const barWidth = Math.max(Math.min(slot * 0.62, MAX_BAR), 2);
  const step = labelStep(slot);
  const patternOf = (index: number) => `${patternBase}-hatch-${index}`;
  const scale = (value: number) => (value / ceiling) * plotH;
  const { active, setActive, plotProps } = useBarPointer(buckets.length);
  const pointed = active === null ? undefined : buckets[active];

  return (
    <figure className="history-bars">
      <div ref={ref} className="history-bars__plot">
        <svg // NOSONAR: gráfico em SVG; role="img" com aria-label é o que o nomeia, não há tag nativa equivalente
          viewBox={`0 0 ${width} ${height}`}
          role="img"
          aria-label={`${story.title}. ${caption}. Os números estão na tabela a seguir.`}
          className="history-bars__svg chart-marks"
          {...plotProps}
        >
          <defs>
            {series.map((s, index) => (
              <pattern key={s.key} id={patternOf(index)} width="6" height="6" patternUnits="userSpaceOnUse" patternTransform="rotate(45)">
                <rect width="2.4" height="6" fill={s.color} />
              </pattern>
            ))}
          </defs>
          {scaleOf.ticks.map((tick) => {
            const y = baseY - scale(tick);
            return (
              <g key={tick}>
                <line x1={LEFT} x2={width - RIGHT} y1={y} y2={y} className={tick === 0 ? "history-bars__baseline" : "history-bars__grid"} />
                <text x={LEFT - 8} y={y + 4} textAnchor="end" className="history-bars__axis">
                  {tick === 0 ? "0" : money.axis(tick)}
                </text>
              </g>
            );
          })}
          {story.brackets && (
            <>
              <BracketMark bracket={story.brackets.previous} buckets={buckets} slot={slot} recent={false} money={money} />
              <BracketMark bracket={story.brackets.recent} buckets={buckets} slot={slot} recent money={money} />
            </>
          )}
          {buckets.map((bucket, index) => {
            const x = LEFT + slot * index + (slot - barWidth) / 2;
            const segments = segmentsOf(bucket, series);
            const showLabel = (buckets.length - 1 - index) % step === 0;
            return (
              <g
                key={bucket.start}
                className={cx("history-bars__bar", "chart-mark", active === index && "is-active")}
                onPointerEnter={() => setActive(index)}
                onPointerDown={() => setActive(index)}
              >
                {/* A área do balão é a coluna inteira, não só a barra. */}
                <rect x={LEFT + slot * index} y={top} width={slot} height={plotH} className="history-bars__hit" />
                {stack(segments, series, scale, baseY, story.focus.has(bucket.start)).map((piece) => (
                  <motion.rect
                    key={piece.key}
                    x={x}
                    width={barWidth}
                    rx={3}
                    fill={piece.upcoming ? `url(#${patternOf(piece.colorIndex)})` : piece.color}
                    stroke={piece.upcoming ? piece.color : undefined}
                    strokeWidth={piece.upcoming ? 1.2 : undefined}
                    className={piece.upcoming ? "history-bars__upcoming" : "history-bars__received"}
                    initial={enter({ height: 0, y: baseY })}
                    animate={{ height: piece.height, y: piece.y }}
                    transition={chartGrow(index)}
                  />
                ))}
                {showLabel && (
                  <text x={x + barWidth / 2} y={height - 8} textAnchor="middle" className="history-bars__axis">
                    {bucketShort(bucket.start, interval)}
                  </text>
                )}
              </g>
            );
          })}
        </svg>
        {pointed && active !== null && (
          <ChartTooltip
            title={bucketTitle(pointed.start, interval)}
            rows={tooltipRows(pointed, series, story.focus.has(pointed.start), money)}
            {...barAnchor(LEFT + slot * active + (slot - barWidth) / 2, barWidth, width)}
            className="history-bars__tooltip"
          />
        )}
      </div>
      {/* A tabela fica dentro de um bloco escondido: uma <table> não encolhe a 1 px
          e, sozinha, alargaria a página. */}
      <div className="sr-only">
        <table>
          <caption>{caption}</caption>
          <thead>
            <tr>
              <th scope="col">Período</th>
              {series.map((s) => (
                <th key={s.key} scope="col">
                  {s.label}
                </th>
              ))}
              <th scope="col">Total</th>
              <th scope="col">A receber</th>
            </tr>
          </thead>
          <tbody>
            {buckets.map((bucket) => {
              const byKey = new Map(segmentsOf(bucket, series).map((s) => [s.series.key, s.received + s.upcoming]));
              return (
                <tr key={bucket.start}>
                  <th scope="row">{bucketLong(bucket.start, interval)}</th>
                  {series.map((s) => (
                    <td key={s.key}>{money.brl(byKey.get(s.key) ?? 0)}</td>
                  ))}
                  <td>{money.brl(bucket.received + bucket.upcoming)}</td>
                  <td>{money.brl(bucket.upcoming)}</td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>
    </figure>
  );
}
