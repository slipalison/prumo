import { motion } from "motion/react";
import { useId, useState, type KeyboardEvent, type PointerEvent } from "react";
import type { Curve, CurvePoint, Projection } from "../../api/objectivesTypes";
import { ChartTooltip } from "../../components/chart/ChartTooltip";
import { EntranceBoundary } from "../../components/chart/EntranceBoundary";
import { niceScale } from "../../lib/chartScale";
import { cx } from "../../lib/cx";
import { formatMonth } from "../../lib/objectives";
import { useMoney } from "../../lib/privacy";
import { chartDraw } from "../../lib/motion";
import { useEntrance } from "../../lib/useEntrance";
import { crossingPoint, curveSummary, labelLayout } from "./objectivesStory";
import { deadlinePoint } from "./needStory";
import "./projection.css";

export type CurveBasis = "nominal" | "today";

type ProjectionChartProps = {
  curve: Curve;
  /** A meta, no número que a pessoa digitou. */
  target: number;
  /** Em reais da época ou de hoje: cada leitura tem a própria curva. */
  basis: CurveBasis;
  /** Meta de renda: os valores são por mês. */
  perMonth: boolean;
  /** O nome do objetivo, para o resumo do leitor de tela. */
  name: string;
  /**
   * A data do cenário base nesta leitura (a meta em reais da época ou de
   * hoje): o ponto onde a linha do base cruza a meta, com o mês escrito.
   */
  eta: Projection | null;
  /** O prazo, `AAAA-MM`: um traço em pé com o nome, quando cai dentro da curva. */
  deadline?: string | null;
};

const W = 640;
const H = 160;
const PAD_Y = 10;
/** A folga do recorte que revela a curva: a ponta arredondada do traço não fica cortada na borda. */
const BLEED = 8;

type Values = { low: number[]; base: number[]; high: number[] };

function valuesOf(points: CurvePoint[], basis: CurveBasis): Values {
  return basis === "nominal"
    ? { low: points.map((p) => p.low), base: points.map((p) => p.base), high: points.map((p) => p.high) }
    : { low: points.map((p) => p.low_today), base: points.map((p) => p.base_today), high: points.map((p) => p.high_today) };
}

const xAt = (index: number, count: number) => (count <= 1 ? W / 2 : (index / (count - 1)) * W);

/**
 * O teto do eixo: um número redondo (`niceScale`) acima do maior valor e da
 * meta, com folga para o rótulo da meta não sair do desenho. Em três
 * intervalos o teto cai sempre num número que o formato compacto escreve sem
 * arredondar ("R$ 1,5 mi", "R$ 750 mil", "R$ 7,5 mil").
 */
function scaleMax(values: Values, target: number): number {
  const top = Math.max(...values.high, target, 0);
  return top > 0 ? niceScale([0, top * 1.08], { includeZero: true, count: 3 }).max : 1;
}

const yAt = (value: number, max: number) => PAD_Y + (1 - Math.max(value, 0) / max) * (H - 2 * PAD_Y);

function line(values: number[], max: number): string {
  return values
    .map((v, i) => `${i === 0 ? "M" : "L"}${xAt(i, values.length).toFixed(2)} ${yAt(v, max).toFixed(2)}`)
    .join(" ");
}

/** A faixa: o otimista da esquerda para a direita, o pessimista de volta. */
function band(values: Values, max: number): string {
  const n = values.high.length;
  if (n < 2) return "";
  const top = values.high.map((v, i) => `${i === 0 ? "M" : "L"}${xAt(i, n).toFixed(2)} ${yAt(v, max).toFixed(2)}`);
  const bottom = values.low
    .map((v, i) => ({ v, i }))
    .reverse()
    .map(({ v, i }) => `L${xAt(i, n).toFixed(2)} ${yAt(v, max).toFixed(2)}`);
  return `${top.join(" ")} ${bottom.join(" ")} Z`;
}

/** Os pontos de ano em ano (e o último), para a tabela do leitor de tela. */
function yearly(points: CurvePoint[]): number[] {
  const indexes = points.map((p, i) => ({ p, i })).filter(({ p }) => p.months % 12 === 0).map(({ i }) => i);
  const last = points.length - 1;
  if (last >= 0 && !indexes.includes(last)) indexes.push(last);
  return indexes;
}

/**
 * A curva projetada do objetivo: a linha do cenário base, a faixa entre o
 * pessimista e o otimista e a linha tracejada da meta, com o ponto dourado
 * onde o base cruza a meta e o mês escrito ao lado (a data que o título do
 * cartão cita). Passar o ponteiro mostra o mês e os três cenários. Quem lê a
 * tela tem o resumo, que começa pela conclusão, e uma tabela de ano em ano;
 * cada valor passa pelo "ocultar valores".
 */
export function ProjectionChart({ curve, target, basis, perMonth, name, eta, deadline = null }: Readonly<ProjectionChartProps>) {
  const money = useMoney();
  const enter = useEntrance();
  const uid = useId();
  const [hover, setHover] = useState<number | null>(null);
  const points = curve.points;
  const values = valuesOf(points, basis);
  const max = scaleMax(values, target);
  const count = points.length;
  const suffix = perMonth ? " por mês" : "";
  const fmt = (v: number) => `${money.compact(v)}${suffix}`;
  const targetY = yAt(target, max);
  const first = points[0];
  const last = points[count - 1];

  const onMove = (event: PointerEvent<HTMLDivElement>) => {
    const rect = event.currentTarget.getBoundingClientRect();
    if (rect.width <= 0 || count === 0) return;
    const ratio = Math.min(Math.max((event.clientX - rect.left) / rect.width, 0), 1);
    setHover(Math.round(ratio * (count - 1)));
  };

  const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key === "Escape") event.currentTarget.blur();
  };

  const hovered = hover === null ? undefined : points[hover];
  const left = hover === null ? 0 : (xAt(hover, count) / W) * 100;
  const readingLabel = basis === "nominal" ? "em reais da época" : "em reais de hoje";
  const crossing = crossingPoint(points, eta);
  const layout = labelLayout(crossing, (values.base[0] ?? 0) >= target);
  const limit = deadlinePoint(points, deadline);
  const targetTop = `${(targetY / H) * 100}%`;
  const scrubAt = hover ?? count - 1;
  const scrubPoint = points[scrubAt];
  const scrubText = scrubPoint
    ? `${formatMonth(scrubPoint.month)}: Otimista ${fmt(values.high[scrubAt] ?? 0)}; Base ${fmt(values.base[scrubAt] ?? 0)}; Pessimista ${fmt(values.low[scrubAt] ?? 0)}`
    : "";
  const deadlineNote = limit ? ` O traço em pé marca o seu prazo, ${limit.month}.` : "";
  const summary =
    first && last
      ? curveSummary({
          name,
          reading: readingLabel,
          projection: eta,
          crossing,
          target: fmt(target),
          start: fmt(values.base[0] ?? 0),
          end: fmt(values.base[count - 1] ?? 0),
          endMonth: formatMonth(last.month),
          low: fmt(values.low[count - 1] ?? 0),
          high: fmt(values.high[count - 1] ?? 0),
        }) + deadlineNote
      : `${name}: sem curva.`;

  return (
    <figure className="proj-chart">
      <div className="proj-chart__grid">
        <div className="proj-chart__axis" aria-hidden="true">
          <span className="proj-chart__tick" style={{ top: `${(yAt(max, max) / H) * 100}%` }}>
            {money.axis(max)}
          </span>
          <span className="proj-chart__tick" style={{ top: `${(yAt(0, max) / H) * 100}%` }}>
            {money.axis(0)}
          </span>
        </div>
        <div
          className="proj-chart__plot chart__plot"
          onPointerMove={onMove}
          onPointerDown={onMove}
          onPointerLeave={() => setHover(null)}
          onPointerCancel={() => setHover(null)}
          data-testid="projection-plot"
        >
          <svg // NOSONAR: gráfico em SVG não vira <img>; role="img" com o aria-label dá o resumo ao leitor de tela.
            viewBox={`0 0 ${W} ${H}`}
            preserveAspectRatio="none"
            role="img"
            aria-label={summary}
          >
            <defs>
              {/* A faixa dos cenários: o tom da série, mais denso junto ao otimista e esvaecendo para o pessimista. */}
              <linearGradient id={`${uid}-band`} x1="0" x2="0" y1="0" y2="1">
                <stop offset="0%" stopColor="var(--series-portfolio)" stopOpacity="0.34" />
                <stop offset="100%" stopColor="var(--series-portfolio)" stopOpacity="0.1" />
              </linearGradient>
              {/* A curva e a faixa se revelam da esquerda para a direita por um recorte, não por
                  `pathLength` (com `vector-effect: non-scaling-stroke` o Chrome corta a linha). A chave
                  é a leitura: trocar de reais da época para reais de hoje redesenha. */}
              <EntranceBoundary>
                <clipPath id={`${uid}-reveal`}>
                  <motion.rect
                    key={basis}
                    x={-BLEED}
                    y={-BLEED}
                    height={H + 2 * BLEED}
                    initial={enter({ width: 0 })}
                    animate={{ width: W + 2 * BLEED }}
                    transition={chartDraw()}
                  />
                </clipPath>
              </EntranceBoundary>
            </defs>
            <line className="proj-chart__baseline" x1={0} x2={W} y1={yAt(0, max)} y2={yAt(0, max)} />
            <line className="proj-chart__target chart-fade" x1={0} x2={W} y1={targetY} y2={targetY} />
            <g clipPath={`url(#${uid}-reveal)`}>
              <path d={band(values, max)} className="proj-chart__band" fill={`url(#${uid}-band)`} />
              <path d={line(values.base, max)} className="proj-chart__base" />
            </g>
          </svg>
          <span className={cx("proj-chart__target-label chart-fade", `is-${layout.target}`)} style={{ top: targetTop }} aria-hidden="true">
            Meta
          </span>
          {limit && (
            <span
              className={cx("proj-chart__deadline chart-fade", limit.fraction > 0.75 && "is-end")}
              style={{ left: `${limit.fraction * 100}%` }}
              aria-hidden="true"
              data-testid="projection-deadline"
            >
              <span className="proj-chart__deadline-label">Prazo {limit.month}</span>
            </span>
          )}
          {crossing && (
            <>
              {/* O ponto surge quando o traço o alcança: a posição dele é a fração do desenho. */}
              <span
                key={`cross-${basis}`}
                className="proj-chart__cross chart-pop"
                style={{ left: `${crossing.fraction * 100}%`, top: targetTop, animationDelay: `calc(var(--chart-dur-draw) * ${crossing.fraction})` }}
                aria-hidden="true"
              />
              <span
                key={`label-${basis}`}
                className={cx("proj-chart__cross-label chart-fade", `is-${layout.crossing}`)}
                style={{ left: `${crossing.fraction * 100}%`, top: targetTop, animationDelay: `calc(var(--chart-dur-draw) * ${crossing.fraction} + var(--dur-fast))` }}
                aria-hidden="true"
              >
                {crossing.month}
              </span>
            </>
          )}
          {count > 1 && (
            <input
              type="range"
              className="chart__scrub"
              aria-label={`Percorrer os meses da curva: ${name}`}
              aria-valuetext={scrubText}
              min={0}
              max={count - 1}
              step={1}
              value={scrubAt}
              onChange={(event) => setHover(Number(event.currentTarget.value))}
              onFocus={() => setHover((current) => current ?? count - 1)}
              onBlur={() => setHover(null)}
              onKeyDown={onKeyDown}
            />
          )}
          {hovered && hover !== null && (
            <>
              <span className="chart__crosshair" style={{ left: `${left}%` }} aria-hidden="true" />
              <span
                className="chart__dot chart__dot--hover"
                style={{ left: `${left}%`, top: `${(yAt(values.base[hover] ?? 0, max) / H) * 100}%`, background: "var(--series-portfolio)", color: "var(--series-portfolio)" }}
                aria-hidden="true"
              />
              <ChartTooltip
                title={formatMonth(hovered.month)}
                left={left}
                rows={[
                  { key: "high", label: "Otimista", value: fmt(values.high[hover] ?? 0) },
                  { key: "base", label: "Base", value: fmt(values.base[hover] ?? 0), color: "var(--series-portfolio)", active: true },
                  { key: "low", label: "Pessimista", value: fmt(values.low[hover] ?? 0) },
                ]}
              />
            </>
          )}
        </div>
        {first && last && (
          <div className="proj-chart__dates" aria-hidden="true">
            <span>hoje</span>
            <span>{formatMonth(last.month)}</span>
          </div>
        )}
      </div>
      {/* A meta tem o nome na própria linha; a legenda fica só com o que não tem. */}
      <figcaption className="proj-chart__legend">
        <span className="proj-chart__key proj-chart__key--base">Cenário base</span>
        <span className="proj-chart__key proj-chart__key--band">Pessimista a otimista</span>
      </figcaption>
      <div className="sr-only">
        <table>
          <caption>{`${name}: projeção ${readingLabel}, de ano em ano`}</caption>
          <thead>
            <tr>
              <th scope="col">Mês</th>
              <th scope="col">Pessimista</th>
              <th scope="col">Base</th>
              <th scope="col">Otimista</th>
            </tr>
          </thead>
          <tbody>
            {yearly(points).map((i) => (
              <tr key={points[i]?.month ?? i}>
                <th scope="row">{formatMonth(points[i]?.month ?? null)}</th>
                <td>{fmt(values.low[i] ?? 0)}</td>
                <td>{fmt(values.base[i] ?? 0)}</td>
                <td>{fmt(values.high[i] ?? 0)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </figure>
  );
}
