import { motion } from "motion/react";
import { useId, useState, type KeyboardEvent } from "react";
import { ChartTooltip } from "../../components/chart/ChartTooltip";
import { cx } from "../../lib/cx";
import { niceScale } from "../../lib/chartScale";
import { isoDay, isoMonthLabel, MONTH_SHORT } from "../../lib/dates";
import { signedMoney } from "../../lib/money";
import { chartGrow } from "../../lib/motion";
import { useEntrance } from "../../lib/useEntrance";
import { useMoney } from "../../lib/privacy";
import { useWidth } from "../../lib/useElementSize";
import type { BridgeMonth } from "./bridgeMonths";

type MonthlyBridgeChartProps = {
  months: readonly BridgeMonth[];
  /** O título-conclusão do painel: o resumo do leitor de tela começa por ele. */
  title: string;
};

const FALLBACK_WIDTH = 640;
const HEIGHT = 220;
const NARROW = 420;
const NARROW_HEIGHT = 180;
const LEFT = 64;
const RIGHT = 8;
const TOP = 18;
const BOTTOM = 26;
const MAX_BAR = 40;
/** O vão de superfície entre duas partes empilhadas. */
const GAP = 1.5;
/** Uma parte nunca some de vez: o menor desenho visível. */
const MIN_PART = 1;
/** A largura mínima, em px, entre dois nomes de mês no eixo. */
const LABEL_SPACE = 44;

type PartKey = "contributions" | "market" | "income";

/**
 * As três partes, de dentro para fora em cada lado do zero: o aporte (cinza,
 * é o que a pessoa pôs), o mercado (dourado: a mensagem, o que o dinheiro fez
 * sozinho) e os proventos (cinza listrado: saíram da carteira para a pessoa).
 */
const PARTS: ReadonlyArray<{ key: PartKey; label: string }> = [
  { key: "contributions", label: "Aporte" },
  { key: "market", label: "Mercado" },
  { key: "income", label: "Proventos" },
];

/** O traço de cada parte no balão: a cor do desenho; os proventos, listrados no desenho, pontilhados aqui. */
const TIP: Record<PartKey, { color: string; dash?: string }> = {
  contributions: { color: "var(--series-context)" },
  market: { color: "var(--series-portfolio)" },
  income: { color: "var(--series-context)", dash: "2 3" },
};

type Piece = { key: PartKey; y: number; height: number };

/** As partes de um mês empilhadas a partir do zero: as positivas para cima, as negativas para baixo. */
function stack(month: BridgeMonth, scale: (value: number) => number, zeroY: number): Piece[] {
  const pieces: Piece[] = [];
  let up = zeroY;
  let down = zeroY;
  for (const part of PARTS) {
    const value = month[part.key];
    if (value === 0) continue;
    const size = Math.max(scale(Math.abs(value)), MIN_PART + GAP);
    if (value > 0) {
      up -= size;
      pieces.push({ key: part.key, y: up + GAP, height: size - GAP });
    } else {
      pieces.push({ key: part.key, y: down, height: size - GAP });
      down += size;
    }
  }
  return pieces;
}

/** "nov/2025" ou, no mês incompleto, "nov/2025 (de 16/11 a 30/11)". */
function monthLong(month: BridgeMonth): string {
  const name = isoMonthLabel(month.month);
  return month.partial ? `${name} (de ${isoDay(month.from)} a ${isoDay(month.to)})` : name;
}

/**
 * Ponte do patrimônio, mês a mês: uma barra por mês, empilhada a partir do
 * zero, com o aporte, o mercado e os proventos (o negativo para baixo), e um
 * traço com a soma do mês por cima, ligado de mês a mês. A soma do maior mês
 * vem escrita. A cor nunca é a única pista: os proventos são listrados, a
 * legenda nomeia as partes, o balão de cada mês lista os números e uma tabela
 * escondida traz tudo para o leitor de tela. Com o olho fechado, o eixo, o
 * balão, o valor escrito e a tabela saem pela máscara. Recebe o dado pronto
 * (`bridgeMonths`), para outra tela poder montá-lo de novo.
 */
export function MonthlyBridgeChart({ months, title }: Readonly<MonthlyBridgeChartProps>) {
  const hatch = useId();
  const enter = useEntrance();
  // O mês apontado (ponteiro, toque ou as setas do teclado): ele fica, os outros recuam, e o balão diz os números.
  const [hover, setHover] = useState<number | null>(null);
  const money = useMoney();
  const { ref, width } = useWidth(FALLBACK_WIDTH);
  const height = width < NARROW ? NARROW_HEIGHT : HEIGHT;
  const plotW = Math.max(width - LEFT - RIGHT, 1);
  const plotH = height - TOP - BOTTOM;
  const ups = months.map((m) => PARTS.reduce((acc, p) => acc + Math.max(m[p.key], 0), 0));
  const downs = months.map((m) => PARTS.reduce((acc, p) => acc + Math.min(m[p.key], 0), 0));
  const s = niceScale([...ups, ...downs, ...months.map((m) => m.total)], { includeZero: true, count: 4 });
  const span = s.max - s.min || 1;
  const yAt = (value: number) => TOP + ((s.max - value) / span) * plotH;
  const scale = (value: number) => (value / span) * plotH;
  const zeroY = yAt(0);
  const slot = plotW / Math.max(months.length, 1);
  const barWidth = Math.max(Math.min(slot * 0.6, MAX_BAR), 3);
  const step = Math.max(1, Math.ceil(LABEL_SPACE / slot));
  const center = (index: number) => LEFT + slot * index + slot / 2;
  const biggest = months.reduce<number | null>(
    (best, m, i) => (best === null || Math.abs(m.total) > Math.abs(months[best]?.total ?? 0) ? i : best),
    null,
  );
  const line = months.map((m, i) => `${i === 0 ? "M" : "L"}${center(i).toFixed(1)} ${yAt(m.total).toFixed(1)}`).join(" ");
  const fill: Record<PartKey, string> = {
    contributions: "var(--series-context)",
    market: "var(--series-portfolio)",
    income: `url(#${hatch})`,
  };
  const caption = "Aporte, mercado, proventos e a soma de cada mês, em reais";
  const describe = (month: BridgeMonth) =>
    `${monthLong(month)}: ${PARTS.map((p) => `${p.label} ${signedMoney(money, month[p.key])}`).join("; ")}; soma ${signedMoney(
      money,
      month.total,
    )}`;
  const last = months.length - 1;
  const pointed = hover === null ? undefined : months[hover];
  const scrubbed = months[hover ?? last];
  const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key === "Escape") {
      setHover(null);
      event.currentTarget.blur();
    }
  };

  return (
    <figure className="bridge-bars">
      <div ref={ref} className="bridge-bars__plot">
        <svg // NOSONAR: gráfico em SVG; role="img" com aria-label é o que o nomeia, não há tag nativa equivalente
          viewBox={`0 0 ${width} ${height}`}
          role="img"
          aria-label={`${title}. ${caption}. Os números estão na tabela a seguir.`}
          className={cx("bridge-bars__svg", hover !== null && "has-active")}
          onPointerLeave={(event) => {
            if (event.pointerType !== "touch") setHover(null);
          }}
        >
          <defs>
            <pattern id={hatch} width="5" height="5" patternUnits="userSpaceOnUse" patternTransform="rotate(45)">
              <rect width="5" height="5" fill="var(--surface-sunken)" />
              <rect width="2.2" height="5" fill="var(--series-context)" />
            </pattern>
          </defs>
          {s.ticks.map((tick) => (
            <g key={tick}>
              <line
                x1={LEFT}
                x2={width - RIGHT}
                y1={yAt(tick)}
                y2={yAt(tick)}
                className={tick === 0 ? "bridge-bars__baseline" : "bridge-bars__grid"}
              />
              <text x={LEFT - 8} y={yAt(tick) + 4} textAnchor="end" className="bridge-bars__axis">
                {tick === 0 ? "0" : money.axis(tick)}
              </text>
            </g>
          ))}
          {months.map((month, index) => {
            const x = center(index) - barWidth / 2;
            const showLabel = (months.length - 1 - index) % step === 0;
            const [year, m] = month.month.split("-");
            const short = `${MONTH_SHORT[Number(m) - 1] ?? m}/${year?.slice(2)}`;
            return (
              <g
                key={month.month}
                className={cx("bridge-bars__month", hover === index && "is-active")}
                onPointerEnter={() => setHover(index)}
                onPointerDown={() => setHover(index)}
              >
                <rect x={LEFT + slot * index} y={TOP} width={slot} height={plotH} className="bridge-bars__hit" />
                {stack(month, scale, zeroY).map((piece) => (
                  <motion.rect
                    key={piece.key}
                    x={x}
                    width={barWidth}
                    rx={2}
                    fill={fill[piece.key]}
                    stroke={piece.key === "income" ? "var(--series-context)" : undefined}
                    strokeWidth={piece.key === "income" ? 1 : undefined}
                    className={`bridge-bars__part is-${piece.key}`}
                    initial={enter({ height: 0, y: zeroY })}
                    animate={{ height: piece.height, y: piece.y }}
                    transition={chartGrow(index)}
                  />
                ))}
                {showLabel && (
                  <text x={center(index)} y={height - 8} textAnchor="middle" className="bridge-bars__axis">
                    {short}
                  </text>
                )}
              </g>
            );
          })}
          {months.length > 1 && <path d={line} className="bridge-bars__total-line" aria-hidden="true" />}
          {months.map((month, index) => (
            <circle
              key={month.month}
              cx={center(index)}
              cy={yAt(month.total)}
              r={2.6}
              className="bridge-bars__total"
              aria-hidden="true"
            />
          ))}
          {biggest !== null && months[biggest] && (
            <text
              x={Math.min(Math.max(center(biggest), LEFT + 30), width - RIGHT - 30)}
              y={months[biggest].total >= 0 ? yAt(Math.max(ups[biggest] ?? 0, months[biggest].total)) - 6 : yAt(Math.min(downs[biggest] ?? 0, months[biggest].total)) + 13}
              textAnchor="middle"
              className="bridge-bars__value"
              aria-hidden="true"
            >
              {signedMoney(money, months[biggest].total)}
            </text>
          )}
        </svg>
        {/* As setas andam pelos meses (Home e End vão às pontas, Esc sai); o leitor de tela ouve o mês e os números. */}
        <input
          type="range"
          className="bridge-bars__scrub"
          min={0}
          max={Math.max(last, 0)}
          step={1}
          value={hover ?? last}
          aria-label="Mês a mês: aporte, mercado e proventos de cada mês"
          aria-valuetext={scrubbed ? describe(scrubbed) : undefined}
          onChange={(event) => setHover(Number(event.currentTarget.value))}
          onFocus={() => setHover((current) => current ?? last)}
          onBlur={() => setHover(null)}
          onKeyDown={onKeyDown}
        />
        {pointed && hover !== null && (
          <ChartTooltip
            className="bridge-bars__tip"
            title={monthLong(pointed)}
            left={(center(hover) / width) * 100}
            rows={[
              ...PARTS.map((p) => ({
                key: p.key,
                label: p.label,
                value: signedMoney(money, pointed[p.key]),
                ...TIP[p.key],
                active: p.key === "market",
              })),
              { key: "total", label: "Soma do mês", value: signedMoney(money, pointed.total) },
            ]}
          />
        )}
      </div>
      <ul className="legend bridge-bars__legend" aria-hidden="true">
        <li className="legend__item">
          <span className="bridge-bars__key is-contributions" />
          <span>Aporte</span>
        </li>
        <li className="legend__item">
          <span className="bridge-bars__key is-market" />
          <span>Mercado</span>
        </li>
        <li className="legend__item">
          <span className="bridge-bars__key is-income" />
          <span>Proventos</span>
        </li>
        <li className="legend__item">
          <span className="bridge-bars__key is-total" />
          <span>Soma do mês</span>
        </li>
      </ul>
      {/* A tabela fica dentro de um bloco escondido: uma <table> não encolhe a 1 px e alargaria a página. */}
      <div className="sr-only">
        <table>
          <caption>{caption}</caption>
          <thead>
            <tr>
              <th scope="col">Mês</th>
              {PARTS.map((p) => (
                <th key={p.key} scope="col">
                  {p.label}
                </th>
              ))}
              <th scope="col">Soma</th>
            </tr>
          </thead>
          <tbody>
            {months.map((month) => (
              <tr key={month.month}>
                <th scope="row">{monthLong(month)}</th>
                {PARTS.map((p) => (
                  <td key={p.key}>{signedMoney(money, month[p.key])}</td>
                ))}
                <td>{signedMoney(money, month.total)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </figure>
  );
}
