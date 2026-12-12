import { motion } from "motion/react";
import { useId } from "react";
import { ChartTooltip, type ChartTooltipRow } from "../../components/chart/ChartTooltip";
import { cx } from "../../lib/cx";
import { plural } from "../../lib/format";
import { niceScale } from "../../lib/chartScale";
import { labelStep } from "../../lib/incomeHistory";
import type { Money } from "../../lib/money";
import { chartGrow } from "../../lib/motion";
import { useMoney } from "../../lib/privacy";
import { useEntrance } from "../../lib/useEntrance";
import { useWidth } from "../../lib/useElementSize";
import { barAnchor } from "../income/useBarPointer";
import type { RhythmBucket } from "./contributionsStory";
import { useScrub } from "./useScrub";

/** Um grupo das barras agrupadas (classe ou carteira), com a cor dele. */
export type BarSeries = { key: string; label: string; color: string };

/** A linha de referência: a média do período ou o que um objetivo pede por mês. */
export type BarReference = { value: number; label: string };

type ContributionBarsProps = {
  buckets: readonly RhythmBucket[];
  /** Vazio no Total; com grupos, a barra empilha a cor de cada um. */
  series: readonly BarSeries[];
  reference: BarReference | null;
  /** Os intervalos que chegaram ao valor do objetivo: dourados (com a legenda dizendo). */
  reached: ReadonlySet<string>;
  /** O título do painel: o resumo do leitor de tela começa por ele. */
  summary: string;
  caption: string;
};

const FALLBACK_WIDTH = 640;
const HEIGHT = 232;
const NARROW = 420;
const NARROW_HEIGHT = 188;
/** Painel largo (a coluna de 2/3 no desktop): as barras ganham altura, a diferença entre os meses fica legível. */
const WIDE = 720;
const WIDE_HEIGHT = 288;
const LEFT = 56;
const RIGHT = 8;
const TOP = 22;
const BOTTOM = 26;
const MAX_BAR = 44;
/** O vão de superfície entre duas partes empilhadas. */
const GAP = 2;
/** A partir desta largura de barra o traço do líquido passa um pouco das bordas dela. */
const NET_OVERHANG = 3;

function heightFor(width: number): number {
  if (width < NARROW) return NARROW_HEIGHT;
  return width >= WIDE ? WIDE_HEIGHT : HEIGHT;
}

type Piece = { key: string; color: string; y: number; height: number };

/** As partes de uma barra agrupada, de baixo para cima na ordem da legenda. */
function stack(bucket: RhythmBucket, series: readonly BarSeries[], scale: (v: number) => number, zeroY: number): Piece[] {
  const pieces: Piece[] = [];
  let top = zeroY;
  for (const s of series) {
    const value = bucket.parts[s.key] ?? 0;
    if (value <= 0) continue;
    const full = Math.max(scale(value), GAP + 1);
    top -= full;
    pieces.push({ key: s.key, color: s.color, y: top + GAP, height: full - GAP });
  }
  return pieces;
}

function tooltipRows(bucket: RhythmBucket, series: readonly BarSeries[], gold: boolean, money: Money): ChartTooltipRow[] {
  const rows: ChartTooltipRow[] =
    series.length > 0
      ? series.filter((s) => (bucket.parts[s.key] ?? 0) > 0).map((s) => ({ key: s.key, label: s.label, value: money.brl(bucket.parts[s.key] ?? 0), color: s.color }))
      : [{ key: "bought", label: "Compras", value: money.brl(bucket.bought), color: gold ? "var(--series-focus)" : "var(--series-context)", active: true }];
  if (bucket.withdrawn > 0) {
    rows.push(
      { key: "withdrawn", label: "Retiradas", value: money.brl(-bucket.withdrawn), color: "var(--series-context)", dash: "3 3" },
      { key: "net", label: "Líquido", value: money.brl(bucket.net), color: "var(--text)" },
    );
  }
  rows.push({ key: "count", label: "Aportes", value: String(bucket.contributions) });
  return rows;
}

/**
 * As barras do Mês a mês (proposta § 4.4): as compras de cada intervalo acima
 * do zero, cinza cheio; as retiradas abaixo, cinza listrado; e, onde houve
 * retirada, um traço curto na tinta do texto no líquido. A referência é uma
 * linha tracejada com o nome e o valor escritos nela. Com um objetivo, o
 * intervalo fechado que chegou ao valor fica dourado; agrupado, cada parte
 * leva a cor do grupo e não há dourado. O maior intervalo leva o valor
 * escrito em cima.
 *
 * Só para quem vê: o resumo e a tabela escondida dizem o mesmo, e o teclado
 * anda pelos intervalos no controle deslizante por cima do desenho.
 */
export function ContributionBars({ buckets, series, reference, reached, summary, caption }: Readonly<ContributionBarsProps>) {
  const hatch = useId();
  const enter = useEntrance();
  const money = useMoney();
  const { ref, width } = useWidth(FALLBACK_WIDTH);
  const height = heightFor(width);
  const plotW = Math.max(width - LEFT - RIGHT, 1);
  const plotH = height - TOP - BOTTOM;
  const scaleOf = niceScale([...buckets.flatMap((b) => [b.bought, -b.withdrawn]), reference?.value ?? 0], { includeZero: true, count: 4 });
  const span = scaleOf.max - scaleOf.min || 1;
  const yOf = (value: number) => TOP + ((scaleOf.max - value) / span) * plotH;
  const zeroY = yOf(0);
  const scale = (value: number) => (value / span) * plotH;
  const slot = plotW / Math.max(buckets.length, 1);
  const barWidth = Math.max(Math.min(slot * 0.62, MAX_BAR), 2);
  const step = labelStep(slot);
  const grouped = series.length > 0;
  const largest = buckets.reduce<RhythmBucket | null>((top, b) => (top === null || b.bought > top.bought ? b : top), null);
  const { active, plotProps, scrubProps } = useScrub(buckets.length, (ratio) => Math.floor(ratio * buckets.length));
  const pointed = active === null ? undefined : buckets[active];
  const xOf = (index: number) => LEFT + slot * index + (slot - barWidth) / 2;
  const valueText = (b: RhythmBucket) => {
    const out = b.withdrawn > 0 ? ", retiradas " + money.brl(b.withdrawn) + ", líquido " + money.brl(b.net) : "";
    return `${b.long}: compras ${money.brl(b.bought)}${out}, ${b.contributions} ${plural(b.contributions, ["aporte", "aportes"])}`;
  };

  return (
    <figure className="contrib-chart">
      <figcaption className="sr-only">{`${summary}. ${caption}. Os números estão na tabela a seguir.`}</figcaption>
      <div ref={ref} className="contrib-plot" {...plotProps}>
        <svg viewBox={`0 0 ${width} ${height}`} className="contrib-plot__svg chart-marks" aria-hidden="true">
          <defs>
            <pattern id={hatch} width="6" height="6" patternUnits="userSpaceOnUse" patternTransform="rotate(45)">
              <rect width="2.4" height="6" fill="var(--series-context)" />
            </pattern>
          </defs>
          {scaleOf.ticks.map((tick) => (
            <g key={tick}>
              <line x1={LEFT} x2={width - RIGHT} y1={yOf(tick)} y2={yOf(tick)} className={tick === 0 ? "contrib-plot__baseline" : "contrib-plot__grid"} />
              <text x={LEFT - 8} y={yOf(tick) + 4} textAnchor="end" className="contrib-plot__axis">
                {tick === 0 ? "0" : money.axis(tick)}
              </text>
            </g>
          ))}
          {buckets.map((bucket, index) => {
            const x = xOf(index);
            const gold = !grouped && reached.has(bucket.key);
            const showLabel = (buckets.length - 1 - index) % step === 0;
            const boughtH = Math.max(scale(bucket.bought), bucket.bought > 0 ? 1 : 0);
            const withdrawnH = scale(bucket.withdrawn);
            return (
              <g key={bucket.key} className={cx("contrib-plot__column", "chart-mark", active === index && "is-active")}>
                {grouped ? (
                  stack(bucket, series, scale, zeroY).map((piece) => (
                    <motion.rect
                      key={piece.key}
                      x={x}
                      width={barWidth}
                      rx={3}
                      fill={piece.color}
                      initial={enter({ height: 0, y: zeroY })}
                      animate={{ height: piece.height, y: piece.y }}
                      transition={chartGrow(index)}
                    />
                  ))
                ) : (
                  <motion.rect
                    x={x}
                    width={barWidth}
                    rx={3}
                    className={gold ? "contrib-plot__bar is-reached" : "contrib-plot__bar"}
                    initial={enter({ height: 0, y: zeroY })}
                    animate={{ height: boughtH, y: zeroY - boughtH }}
                    transition={chartGrow(index)}
                  />
                )}
                {bucket.withdrawn > 0 && (
                  <motion.rect
                    x={x}
                    width={barWidth}
                    rx={3}
                    fill={`url(#${hatch})`}
                    className="contrib-plot__withdrawn"
                    initial={enter({ height: 0 })}
                    animate={{ height: withdrawnH }}
                    y={zeroY}
                    transition={chartGrow(index)}
                  />
                )}
                {bucket.withdrawn > 0 && !grouped && (
                  <line
                    x1={x - NET_OVERHANG}
                    x2={x + barWidth + NET_OVERHANG}
                    y1={yOf(bucket.net)}
                    y2={yOf(bucket.net)}
                    className="contrib-plot__net chart-fade"
                  />
                )}
                {!grouped && !money.hidden && bucket === largest && bucket.bought > 0 && (
                  <text x={x + barWidth / 2} y={zeroY - boughtH - 6} textAnchor="middle" className="contrib-plot__value chart-fade">
                    {money.compact(bucket.bought)}
                  </text>
                )}
                {showLabel && (
                  <text x={x + barWidth / 2} y={height - 8} textAnchor="middle" className="contrib-plot__axis">
                    {bucket.label}
                  </text>
                )}
              </g>
            );
          })}
          {reference && reference.value > 0 && (
            <g className="contrib-plot__reference chart-fade">
              <line x1={LEFT} x2={width - RIGHT} y1={yOf(reference.value)} y2={yOf(reference.value)} />
              <text x={width - RIGHT} y={yOf(reference.value) - 6} textAnchor="end">
                {money.hidden ? reference.label : `${reference.label} ${money.axis(reference.value)}`}
              </text>
            </g>
          )}
        </svg>
        {buckets.length > 1 && <input type="range" {...scrubProps} aria-label="Percorrer os meses do gráfico" aria-valuetext={pointed ? valueText(pointed) : undefined} />}
        {pointed && active !== null && (
          <ChartTooltip
            title={pointed.long}
            rows={tooltipRows(pointed, series, !grouped && reached.has(pointed.key), money)}
            {...barAnchor(xOf(active), barWidth, width)}
          />
        )}
      </div>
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
              <th scope="col">Compras</th>
              <th scope="col">Retiradas</th>
              <th scope="col">Líquido</th>
              <th scope="col">Aportes</th>
            </tr>
          </thead>
          <tbody>
            {buckets.map((b) => (
              <tr key={b.key}>
                <th scope="row">{b.long}</th>
                {series.map((s) => (
                  <td key={s.key}>{money.brl(b.parts[s.key] ?? 0)}</td>
                ))}
                <td>{money.brl(b.bought)}</td>
                <td>{money.brl(b.withdrawn)}</td>
                <td>{money.brl(b.net)}</td>
                <td>{b.contributions}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </figure>
  );
}
