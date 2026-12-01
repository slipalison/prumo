import { motion } from "motion/react";
import { useId } from "react";
import type { IncomeMonth } from "../../api/incomeTypes";
import { ChartTooltip, type ChartTooltipRow } from "../../components/chart/ChartTooltip";
import { cx } from "../../lib/cx";
import { niceScale } from "../../lib/chartScale";
import { useMoney } from "../../lib/privacy";
import { barGeometry, barsSummary, monthLabel, monthShort } from "../../lib/income";
import { bucketLong } from "../../lib/incomeHistory";
import { chartGrow, DURATION } from "../../lib/motion";
import { useEntrance } from "../../lib/useEntrance";
import { useWidth } from "../../lib/useElementSize";
import { monthRange, monthsAtGoal } from "./incomeStory";
import { barAnchor, useBarPointer } from "./useBarPointer";
import "./monthlyBars.css";

/** `2025-12` → "Dezembro de 2025". */
function monthTitle(month: string): string {
  const text = bucketLong(month, "month");
  return text.charAt(0).toUpperCase() + text.slice(1);
}

type MonthTooltipProps = { month: IncomeMonth; anchor: { left: number; flip: boolean }; focus: boolean };

/** O balão do mês apontado: o recebido e, se houver, o a receber, com o mesmo desenho das barras. */
function MonthTooltip({ month, anchor, focus }: Readonly<MonthTooltipProps>) {
  const money = useMoney();
  const rows: ChartTooltipRow[] = [
    { key: "received", label: "Recebido", value: money.brl(month.received), color: focus ? "var(--series-focus)" : "var(--series-context)", active: true },
  ];
  if (month.upcoming > 0) {
    // O a receber é o listrado no desenho: no balão, o traço tracejado.
    rows.push({ key: "upcoming", label: "A receber", value: money.brl(month.upcoming), color: "var(--series-context)", dash: "3 3" });
  }
  return <ChartTooltip title={monthTitle(month.month)} rows={rows} left={anchor.left} flip={anchor.flip} className="income-bars__tooltip" />;
}

type MonthlyBarsProps = {
  months: IncomeMonth[];
  /** Hoje (`AAAA-MM-DD`): o mês de hoje ainda não fechou e não conta para a meta. */
  today: string;
  /** Meta de renda mensal: uma linha tracejada atravessa o gráfico, e o mês fechado que chegou a ela fica dourado. */
  goal?: number | null;
  /** O título-conclusão do painel: o resumo do leitor de tela começa por ele. */
  conclusion?: string;
};

/** Largura de partida (e a de quem não mede, como o teste); depois vale a do painel. */
const FALLBACK_WIDTH = 640;
const HEIGHT = 220;
/** No celular o gráfico é mais baixo: a altura da tela pesa mais que a do desenho. */
const NARROW = 420;
const NARROW_HEIGHT = 176;
const LEFT = 56;
const RIGHT = 8;
const TOP = 14;
const BOTTOM = 26;
/** O que chega depois das barras (o valor escrito, a linha da meta): aparece quando elas terminam de crescer. */
const LATE = { animationDelay: "var(--chart-dur-grow)" };
/** A barra não passa disto, para não virar um bloco quando o gráfico é largo. */
const MAX_BAR = 48;

/**
 * Barras mensais empilhadas: o recebido (cheio) embaixo e o a receber
 * (listrado) em cima. Cinza por padrão; dourado só no que sustenta o título
 * (docs/design.md, "Gráficos e números"): com meta, o mês fechado que chegou a
 * ela; sem meta, o valor do maior e do menor mês fica escrito sobre a barra. A
 * meta é uma referência neutra, com o rótulo na própria linha. A cor nunca é a
 * única pista: o listrado muda o desenho, a legenda diz o nome e uma tabela
 * escondida traz todos os números para o leitor de tela.
 */
export function MonthlyBars({ months, today, goal, conclusion }: Readonly<MonthlyBarsProps>) {
  const patternId = useId();
  const enter = useEntrance();
  const money = useMoney();
  const { ref, width } = useWidth(FALLBACK_WIDTH);
  const plotW = width - LEFT - RIGHT;
  const height = width < NARROW ? NARROW_HEIGHT : HEIGHT;
  const plotH = height - TOP - BOTTOM;
  const baseY = TOP + plotH;
  const scale = niceScale([...months.map((m) => m.received + m.upcoming), goal ?? 0], { includeZero: true, count: 3 });
  const ceiling = scale.max;
  const atGoal = goal ? monthsAtGoal(months, today, goal) : new Set<string>();
  // Sem meta, o título fala do maior e do menor mês: o valor deles vai escrito na barra.
  const range = goal ? null : monthRange(months, today);
  const labeled = new Set(range ? [range.max.month, range.min.month] : []);
  // A coluna inteira do mês responde ao ponteiro (não só a barra, que num mês
  // fraco é um fio); a barra desenhada fica centrada nela.
  const slot = plotW / Math.max(months.length, 1);
  const bars = barGeometry(months, plotW, plotH, ceiling).map((bar) => {
    const barWidth = Math.min(slot * 0.62, MAX_BAR);
    return { ...bar, x: bar.x + (bar.width - barWidth) / 2, width: barWidth };
  });
  const { active: hover, setActive: setHover, plotProps } = useBarPointer(months.length);
  const hovered = hover === null ? undefined : bars[hover];
  const hoveredMonth = hover === null ? undefined : months[hover];
  const ticks = scale.ticks;
  const goalY = goal ? baseY - (goal / ceiling) * plotH : null;

  return (
    <figure className="income-bars">
      <div ref={ref} className="income-bars__plot">
        <svg // NOSONAR: gráfico em SVG; role="img" com aria-label é o que o nomeia, não há tag nativa equivalente
          viewBox={`0 0 ${width} ${height}`}
          role="img"
          aria-label={conclusion ? `${conclusion}. ${barsSummary(months, money.brl)}` : barsSummary(months, money.brl)}
          className="income-bars__svg chart-marks"
          {...plotProps}
        >
          <defs>
            <pattern id={patternId} width="6" height="6" patternUnits="userSpaceOnUse" patternTransform="rotate(45)">
              <rect width="6" height="6" className="income-bars__hatch-bg" />
              <rect width="2.4" height="6" className="income-bars__hatch" />
            </pattern>
          </defs>
          {ticks.map((tick) => {
            const y = baseY - (tick / ceiling) * plotH;
            return (
              <g key={tick}>
                <line x1={LEFT} x2={width - RIGHT} y1={y} y2={y} className="income-bars__grid" />
                <text x={LEFT - 8} y={y + 4} textAnchor="end" className="income-bars__axis">
                  {tick === 0 ? "0" : money.axis(tick)}
                </text>
              </g>
            );
          })}
          {bars.map((bar, index) => {
            const month = months[index];
            if (!month) return null;
            const x = LEFT + bar.x;
            return (
              // O grupo do mês (coluna, barras e rótulo) responde ao ponteiro: a
              // barra fica por cima da coluna, e o `pointerenter` só chega a
              // quem está sob o ponteiro e aos ancestrais dele.
              <g
                key={bar.month}
                className={cx("chart-mark", hover === index && "is-active")}
                onPointerEnter={() => setHover(index)}
                onPointerDown={() => setHover(index)}
              >
                <rect
                  x={LEFT + slot * index}
                  y={TOP}
                  width={slot}
                  height={plotH}
                  className="income-bars__hit"
                  data-testid={`income-bars-hit-${bar.month}`}
                />
                <motion.rect
                  x={x}
                  width={bar.width}
                  rx={4}
                  className={`income-bars__received${atGoal.has(bar.month) ? " is-focus" : ""}`}
                  initial={enter({ height: 0, y: baseY })}
                  animate={{ height: bar.receivedHeight, y: baseY - bar.receivedHeight }}
                  transition={chartGrow(index)}
                />
                {bar.upcomingHeight > 0 && (
                  <motion.rect
                    x={x}
                    width={bar.width}
                    rx={4}
                    fill={`url(#${patternId})`}
                    className="income-bars__upcoming"
                    initial={enter({ height: 0, y: baseY })}
                    animate={{
                      height: bar.upcomingHeight,
                      y: baseY - bar.receivedHeight - bar.upcomingHeight,
                    }}
                    transition={chartGrow(index, DURATION.fast)}
                  />
                )}
                {labeled.has(bar.month) && month.received > 0 && (
                  <text
                    x={x + bar.width / 2}
                    y={baseY - bar.receivedHeight - bar.upcomingHeight - 6}
                    textAnchor="middle"
                    className="income-bars__value chart-fade"
                    style={LATE}
                  >
                    {money.compact(month.received)}
                  </text>
                )}
                <text x={x + bar.width / 2} y={height - 8} textAnchor="middle" className="income-bars__axis">
                  {monthShort(bar.month)}
                </text>
              </g>
            );
          })}
          {goalY !== null && goal ? (
            <g className="chart-fade" style={LATE}>
              <line x1={LEFT} x2={width - RIGHT} y1={goalY} y2={goalY} className="income-bars__goal" />
              <text x={width - RIGHT} y={goalY - 6} textAnchor="end" className="income-bars__goal-label">
                {`meta ${money.compact(goal)}`}
              </text>
            </g>
          ) : null}
        </svg>
        {hovered && hoveredMonth && (
          <MonthTooltip
            month={hoveredMonth}
            anchor={barAnchor(LEFT + hovered.x, hovered.width, width)}
            focus={atGoal.has(hoveredMonth.month)}
          />
        )}
      </div>
      <ul className="income-legend" aria-label="Legenda">
        <li>
          <span className="income-legend__swatch income-legend__swatch--received" aria-hidden="true" /> Recebido
        </li>
        {atGoal.size > 0 && (
          <li>
            <span className="income-legend__swatch income-legend__swatch--focus" aria-hidden="true" /> Chegou à meta
          </li>
        )}
        <li>
          <span className="income-legend__swatch income-legend__swatch--upcoming" aria-hidden="true" /> A receber
        </li>
      </ul>
      <table className="sr-only">
        <caption>Renda líquida por mês, últimos 12 meses</caption>
        <thead>
          <tr>
            <th scope="col">Mês</th>
            <th scope="col">Recebido</th>
            <th scope="col">A receber</th>
          </tr>
        </thead>
        <tbody>
          {months.map((m) => (
            <tr key={m.month}>
              <th scope="row">{monthLabel(m.month)}</th>
              <td>{money.brl(m.received)}</td>
              <td>{money.brl(m.upcoming)}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </figure>
  );
}
