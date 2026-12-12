import { motion } from "motion/react";
import { useId } from "react";
import type { ContributionPoint, ContributionsOverview } from "../../api/contributionsTypes";
import { ChartTooltip } from "../../components/chart/ChartTooltip";
import { HowToRead } from "../../components/HowToRead";
import { Panel } from "../../components/Layout";
import { Segmented } from "../../components/Segmented";
import { cx } from "../../lib/cx";
import { niceScale } from "../../lib/chartScale";
import { isoDay } from "../../lib/dates";
import { plural } from "../../lib/format";
import { chartGrow } from "../../lib/motion";
import { useMoney } from "../../lib/privacy";
import { useEntrance } from "../../lib/useEntrance";
import { useWidth } from "../../lib/useElementSize";
import { useViewChoice } from "../../lib/viewChoice";
import { barAnchor } from "../income/useBarPointer";
import { SIZES_HOW_TO } from "./contributionsHowTo";
import { periodPhrase, pointsTitle, sizeBins, sizesReading, sizesTitle, type SizeBin } from "./contributionsStory";
import { useScrub } from "./useScrub";

type View = "bins" | "points";

const VIEWS = [
  { id: "bins", label: "Faixas de valor" },
  { id: "points", label: "Cada aporte" },
] as const;
const VIEW_IDS: readonly View[] = ["bins", "points"];

/** Com menos aportes que isto, as faixas não dizem muito (proposta § 4.6). */
const MIN_FOR_BINS = 5;

const FALLBACK_WIDTH = 420;
const HEIGHT = 200;
const LEFT = 12;
const RIGHT = 12;
const TOP = 30;
/** No histograma, os nomes da média e da mediana moram acima do desenho, em duas linhas. */
const HIST_TOP = 48;
/** Espaço para um rótulo do eixo de baixo ("R$ 10 mil") sem encostar no vizinho. */
const AXIS_LABEL = 56;
const BOTTOM = 26;
const AXIS_LEFT = 52;

type SizesProps = { overview: ContributionsOverview; portfolioName: ((id: string) => string | null) | null };

/**
 * Tamanho dos aportes (proposta § 4.6): "o valor médio diz a verdade sobre os
 * meus aportes?". Faixas de valor (o histograma, com a média e a mediana em
 * pé) ou Cada aporte (um ponto por aporte no tempo). O "Como ler" fica no fim:
 * é a única leitura que pede explicação.
 */
export function SizesPanel({ overview, portfolioName }: Readonly<SizesProps>) {
  const money = useMoney();
  const viewId = useId();
  const [view, setView] = useViewChoice<View>("aportes.tamanho", VIEW_IDS, "bins");
  const points = overview.points;
  const when = periodPhrase(overview);
  const bins = sizeBins(points);
  const few = points.length < MIN_FOR_BINS;
  const titleBins = few ? [] : bins;
  const title = view === "bins" ? sizesTitle(titleBins, points.length, when, money) : pointsTitle(points, when, money);
  const { mean, median } = overview.totals;
  const reading = sizesReading(points, mean, median, money);

  return (
    <Panel
      title={title}
      subtitle={view === "bins" ? "Quantos aportes caíram em cada faixa de valor" : "Cada aporte no tempo, pelo valor"}
      className="contrib-sizes"
      info="Cada aporte é um dia de compras numa carteira, pelo valor das compras com as taxas. Nas faixas, a altura é quantos aportes caíram ali; os traços em pé marcam a média e a mediana. Em Cada aporte, um ponto por aporte, com a média tracejada."
      infoLabel="Como ler o Tamanho dos aportes"
    >
      <div className="contrib-controls">
        <fieldset aria-labelledby={viewId} className="contrib-controls__group">
          <span id={viewId} className="contrib-controls__label">
            Ver como
          </span>
          <Segmented label="Visão do Tamanho dos aportes" options={VIEWS} value={view} onChange={setView} className="contrib-segmented" />
        </fieldset>
      </div>
      {points.length === 0 && <p className="field__hint">Nenhum aporte nesse período.</p>}
      {points.length > 0 && view === "bins" && few && (
        <p className="field__hint">
          Com {points.length} {plural(points.length, ["aporte", "aportes"])} no período, as faixas não dizem muito:{" "}
          {plural(points.length, ["ele está", "eles estão"])} na lista abaixo.
        </p>
      )}
      {points.length > 0 && view === "bins" && !few && <Histogram bins={bins} mean={mean} median={median} summary={title} when={when} />}
      {points.length > 0 && view === "points" && <PointsChart points={points} mean={mean} summary={title} when={when} portfolioName={portfolioName} />}
      {points.length > 0 && <HowToRead measures={SIZES_HOW_TO.measures} scale={SIZES_HOW_TO.scale} yours={reading ?? undefined} />}
    </Panel>
  );
}

type HistogramProps = { bins: readonly SizeBin[]; mean: number | null; median: number | null; summary: string; when: string };

/** O histograma: barras cinza por faixa, a contagem em cima, a média e a mediana em pé com o nome na linha. */
function Histogram({ bins, mean, median, summary, when }: Readonly<HistogramProps>) {
  const money = useMoney();
  const enter = useEntrance();
  const { ref, width } = useWidth(FALLBACK_WIDTH);
  const plotW = Math.max(width - LEFT - RIGHT, 1);
  const plotH = HEIGHT - HIST_TOP - BOTTOM;
  const baseY = HIST_TOP + plotH;
  const top = Math.max(...bins.map((b) => b.count), 1);
  const slot = plotW / Math.max(bins.length, 1);
  const barW = Math.max(slot - 4, 2);
  const low = bins[0]?.from ?? 0;
  const high = bins.at(-1)?.to ?? 1;
  const xOfValue = (value: number) => LEFT + ((value - low) / (high - low || 1)) * plotW;
  const { active, plotProps, scrubProps } = useScrub(bins.length, (ratio) => Math.floor(ratio * bins.length));
  const pointed = active === null ? undefined : bins[active];
  const binText = (b: SizeBin) => `de ${money.axis(b.from)} a ${money.axis(b.to)}: ${b.count} ${plural(b.count, ["aporte", "aportes"])}`;
  const marks = [
    { key: "median", label: "mediana", value: median },
    { key: "mean", label: "média", value: mean },
  ].filter((m): m is { key: string; label: string; value: number } => m.value !== null);
  // Média e mediana perto demais: os nomes sobem um acima do outro.
  const close = marks.length === 2 && Math.abs(xOfValue(marks[0]?.value ?? 0) - xOfValue(marks[1]?.value ?? 0)) < 64;

  return (
    <figure className="contrib-chart">
      <figcaption className="sr-only">{`${summary}. Aportes por faixa de valor, ${when}. Os números estão na tabela a seguir.`}</figcaption>
      <div ref={ref} className="contrib-plot" {...plotProps}>
        <svg viewBox={`0 0 ${width} ${HEIGHT}`} className="contrib-plot__svg chart-marks" aria-hidden="true">
          <line x1={LEFT} x2={width - RIGHT} y1={baseY} y2={baseY} className="contrib-plot__baseline" />
          {bins.map((b, index) => {
            const h = b.count === 0 ? 0 : Math.max((b.count / top) * plotH, 2);
            const x = LEFT + slot * index + 2;
            return (
              <g key={b.from} className={cx("contrib-plot__column", "chart-mark", active === index && "is-active")}>
                <motion.rect
                  x={x}
                  width={barW}
                  rx={3}
                  className="contrib-plot__bar"
                  initial={enter({ height: 0, y: baseY })}
                  animate={{ height: h, y: baseY - h }}
                  transition={chartGrow(index)}
                />
                {b.count > 0 && (
                  <text x={x + barW / 2} y={baseY - h - 5} textAnchor="middle" className="contrib-plot__count chart-fade">
                    {b.count}
                  </text>
                )}
              </g>
            );
          })}
          {axisLabels(bins, slot, plotW).map((b) => (
            <text key={b.from} x={LEFT + slot * bins.indexOf(b)} y={HEIGHT - 8} textAnchor="start" className="contrib-plot__axis">
              {money.axis(b.from)}
            </text>
          ))}
          <text x={width - RIGHT} y={HEIGHT - 8} textAnchor="end" className="contrib-plot__axis">
            {money.axis(high)}
          </text>
          {marks.map((m, index) => {
            const x = xOfValue(m.value);
            const y = close && index === 1 ? 12 : 26;
            return (
              <g key={m.key} className={cx("contrib-plot__mark", `contrib-plot__mark--${m.key}`, "chart-fade")}>
                <line x1={x} x2={x} y1={30} y2={baseY} />
                <text x={x} y={y - 2} textAnchor={x > width * 0.75 ? "end" : "middle"}>
                  {m.label}
                </text>
              </g>
            );
          })}
        </svg>
        <input type="range" {...scrubProps} aria-label="Percorrer as faixas de valor" aria-valuetext={pointed ? binText(pointed) : undefined} />
        {pointed && active !== null && (
          <ChartTooltip
            title={`De ${money.axis(pointed.from)} a ${money.axis(pointed.to)}`}
            rows={[{ key: "count", label: "Aportes", value: String(pointed.count), active: true }]}
            {...barAnchor(LEFT + slot * active, barW, width)}
          />
        )}
      </div>
      <div className="sr-only">
        <table>
          <caption>Aportes por faixa de valor</caption>
          <thead>
            <tr>
              <th scope="col">Faixa</th>
              <th scope="col">Aportes</th>
            </tr>
          </thead>
          <tbody>
            {bins.map((b) => (
              <tr key={b.from}>
                <th scope="row">{`de ${money.axis(b.from)} a ${money.axis(b.to)}`}</th>
                <td>{b.count}</td>
              </tr>
            ))}
          </tbody>
        </table>
        {median !== null && <p>{`Mediana: ${money.brl(median)}.`}</p>}
        {mean !== null && <p>{`Média: ${money.brl(mean)}.`}</p>}
      </div>
    </figure>
  );
}

type PointsProps = {
  points: readonly ContributionPoint[];
  mean: number | null;
  summary: string;
  when: string;
  portfolioName: ((id: string) => string | null) | null;
};

const dayNumber = (date: string) => Date.parse(`${date}T12:00:00Z`) / 86_400_000;

/** Cada aporte: um ponto por aporte (data × valor), a média tracejada com o nome na linha. */
function PointsChart({ points, mean, summary, when, portfolioName }: Readonly<PointsProps>) {
  const money = useMoney();
  const { ref, width } = useWidth(FALLBACK_WIDTH);
  const ordered = [...points].sort((a, b) => a.date.localeCompare(b.date));
  const scale = niceScale(
    ordered.map((p) => p.value),
    { includeZero: true, count: 4 },
  );
  const plotW = Math.max(width - AXIS_LEFT - RIGHT, 1);
  const plotH = HEIGHT - TOP - BOTTOM;
  const first = dayNumber(ordered[0]?.date ?? "2000-01-01");
  const last = dayNumber(ordered.at(-1)?.date ?? "2000-01-01");
  const xOf = (date: string) => AXIS_LEFT + (last === first ? plotW / 2 : ((dayNumber(date) - first) / (last - first)) * plotW);
  const yOf = (value: number) => TOP + (1 - (value - scale.min) / (scale.max - scale.min || 1)) * plotH;
  const { active, plotProps, scrubProps } = useScrub(ordered.length, (ratio) => nearestIndex(ordered, first + ratio * (last - first)));
  const pointed = active === null ? undefined : ordered[active];
  const where = (p: ContributionPoint) => (portfolioName ? portfolioName(p.portfolio_id) : null);
  const pointText = (p: ContributionPoint) => [isoDay(p.date, true), where(p), money.brl(p.value)].filter(Boolean).join(", ");

  return (
    <figure className="contrib-chart">
      <figcaption className="sr-only">{`${summary}. Cada aporte no tempo, ${when}. Os números estão na tabela a seguir.`}</figcaption>
      <div ref={ref} className="contrib-plot" {...plotProps}>
        <svg viewBox={`0 0 ${width} ${HEIGHT}`} className="contrib-plot__svg" aria-hidden="true">
          {scale.ticks.map((tick) => (
            <g key={tick}>
              <line x1={AXIS_LEFT} x2={width - RIGHT} y1={yOf(tick)} y2={yOf(tick)} className={tick === 0 ? "contrib-plot__baseline" : "contrib-plot__grid"} />
              <text x={AXIS_LEFT - 8} y={yOf(tick) + 4} textAnchor="end" className="contrib-plot__axis">
                {tick === 0 ? "0" : money.axis(tick)}
              </text>
            </g>
          ))}
          {mean !== null && (
            <g className="contrib-plot__reference chart-fade">
              <line x1={AXIS_LEFT} x2={width - RIGHT} y1={yOf(mean)} y2={yOf(mean)} />
              <text x={width - RIGHT} y={yOf(mean) - 6} textAnchor="end">
                média
              </text>
            </g>
          )}
          {ordered.map((p, index) => (
            <circle
              key={`${p.date}:${p.portfolio_id}`}
              cx={xOf(p.date)}
              cy={yOf(p.value)}
              r={active === index ? 6 : 4}
              className={cx("contrib-plot__dot", "chart-fade", active === index && "is-active")}
            />
          ))}
          <text x={AXIS_LEFT} y={HEIGHT - 8} textAnchor="start" className="contrib-plot__axis">
            {isoDay(ordered[0]?.date ?? "", true)}
          </text>
          <text x={width - RIGHT} y={HEIGHT - 8} textAnchor="end" className="contrib-plot__axis">
            {isoDay(ordered.at(-1)?.date ?? "", true)}
          </text>
        </svg>
        <input type="range" {...scrubProps} aria-label="Percorrer os aportes do gráfico" aria-valuetext={pointed ? pointText(pointed) : undefined} />
        {pointed && (
          <ChartTooltip
            title={isoDay(pointed.date, true)}
            rows={[
              ...(where(pointed) ? [{ key: "portfolio", label: "Carteira", value: where(pointed) ?? "" }] : []),
              { key: "value", label: "Aporte", value: money.brl(pointed.value), color: "var(--series-context)", active: true },
            ]}
            left={(xOf(pointed.date) / width) * 100}
          />
        )}
      </div>
      <div className="sr-only">
        <table>
          <caption>{`Cada aporte, ${when}`}</caption>
          <thead>
            <tr>
              <th scope="col">Data</th>
              {portfolioName && <th scope="col">Carteira</th>}
              <th scope="col">Valor</th>
            </tr>
          </thead>
          <tbody>
            {ordered.map((p) => (
              <tr key={`${p.date}:${p.portfolio_id}`}>
                <th scope="row">{isoDay(p.date, true)}</th>
                {portfolioName && <td>{portfolioName(p.portfolio_id)}</td>}
                <td>{money.brl(p.value)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </figure>
  );
}

/** Os começos de faixa escritos no eixo: espaçados para caber, e longe do rótulo do fim (o valor mais alto). */
function axisLabels(bins: readonly SizeBin[], slot: number, plotW: number): SizeBin[] {
  const step = Math.max(1, Math.ceil(AXIS_LABEL / Math.max(slot, 1)));
  return bins.filter((_, index) => index % step === 0 && slot * index <= plotW - AXIS_LABEL * 2);
}

/** O aporte mais perto de um dia (o ponteiro anda pelo tempo, não pelo índice). */
function nearestIndex(points: readonly ContributionPoint[], day: number): number {
  let best = 0;
  let distance = Number.POSITIVE_INFINITY;
  points.forEach((p, index) => {
    const d = Math.abs(dayNumber(p.date) - day);
    if (d < distance) {
      distance = d;
      best = index;
    }
  });
  return best;
}
