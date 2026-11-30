import { motion } from "motion/react";
import { useId, useState, type PointerEvent } from "react";
import { niceScale, spreadLabels, type NiceScale } from "../../lib/chartScale";
import { isoDay, spansYears } from "../../lib/dates";
import { DURATION, SPRING } from "../../lib/motion";
import { useElementSize } from "../../lib/useElementSize";
import { Swatch } from "./Legend";

export type ChartSeries = {
  key: string;
  label: string;
  /** Cor da linha (variável CSS, uma `--series-*`); o texto nunca usa a cor da série. */
  color: string;
  /** Tracejado do SVG: a segunda pista, além da cor. */
  dash?: string;
  /** Preenche a área até a base (o patrimônio). */
  area?: boolean;
  /**
   * O peso no desenho (docs/design.md, "Gráficos e números"): `focus` é a
   * série da mensagem (traço mais grosso, desenhada por cima, rótulo em
   * negrito); `context` recua (traço fino). Padrão: `normal`.
   */
  weight?: "focus" | "normal" | "context";
  values: Array<number | null>;
};

/**
 * Um ponto marcado no desenho (o pico, o fundo e a volta de uma queda): uma
 * bolinha numerada na posição da data, na altura do valor. O número liga a
 * marca ao texto que quem usa escreve ao lado (data e valor), então o desenho
 * em si é só para quem vê.
 */
export type ChartMark = {
  key: string;
  /** Posição na lista de datas. */
  index: number;
  value: number;
  /** O que vai dentro da bolinha ("1", "2", "3"). */
  text: string;
  /** Cor da borda: a da série marcada. */
  color: string;
};

type LineChartProps = {
  dates: string[];
  series: ChartSeries[];
  /** O valor no balão do ponteiro e no rótulo da ponta. */
  format: (value: number) => string;
  /** As marcas do eixo; recebe o passo, para escolher as casas (padrão: `format`). */
  formatTick?: (value: number, step: number) => string;
  /** Resumo para o leitor de tela, que começa pela conclusão; os números estão na tabela. */
  label: string;
  /** Inclui o zero na escala e desenha a linha dele (rentabilidade). */
  zeroLine?: boolean;
  /** A escala parte do zero (patrimônio). */
  fromZero?: boolean;
  /**
   * A escala já decidida, no lugar da que cabe nos dados da série: vários
   * gráficos lado a lado na mesma escala (pequenos múltiplos).
   */
  scale?: NiceScale;
  /**
   * O nome e o último valor de cada série na ponta direita da linha (rótulo
   * direto, em vez de legenda longe do dado). Num painel estreito (< 480 px)
   * os rótulos saem para o desenho caber: quem usa mostra os valores em outro
   * lugar nessa largura (a legenda que liga e desliga, por exemplo).
   */
  endLabels?: boolean;
  /** Como a data do balão e das pontas do eixo aparece (padrão: `dd/mm/aaaa`). Série mensal: `nov/2026`. */
  formatDate?: (date: string) => string;
  /** Pontos marcados sobre o desenho (ver `ChartMark`). */
  marks?: ChartMark[];
};

const W = 640;
const H = 220;
const PAD_Y = 12;
/** A distância mínima entre dois rótulos da ponta, em px (uma linha de texto pequeno). */
const LABEL_GAP = 17;
/** Altura de partida do desenho (e a de quem não mede, como o teste). */
const FALLBACK_SIZE = { width: W, height: H };
const STROKE: Record<NonNullable<ChartSeries["weight"]>, number> = { focus: 3, normal: 2, context: 1.5 };
const LAYER: Record<NonNullable<ChartSeries["weight"]>, number> = { context: 0, normal: 1, focus: 2 };

function scaleOf(series: ChartSeries[], zeroLine: boolean, fromZero: boolean): NiceScale {
  const values = series.flatMap((s) => s.values.filter((v): v is number => v !== null && Number.isFinite(v)));
  return niceScale(values, { includeZero: zeroLine || fromZero });
}

const xAt = (index: number, count: number) => (count <= 1 ? W / 2 : (index / (count - 1)) * W);
const yAt = (value: number, s: NiceScale) => PAD_Y + (1 - (value - s.min) / (s.max - s.min)) * (H - 2 * PAD_Y);

/** Caminho da linha, interrompido onde falta valor. */
function linePath(values: Array<number | null>, s: NiceScale): string {
  let path = "";
  let pen = false;
  values.forEach((value, index) => {
    if (value === null) {
      pen = false;
      return;
    }
    path += `${pen ? "L" : "M"}${xAt(index, values.length).toFixed(2)} ${yAt(value, s).toFixed(2)} `;
    pen = true;
  });
  return path.trim();
}

/**
 * A área até a base, do primeiro ao último valor da série (uma série que
 * começa depois ou termina antes das datas do gráfico, como a carteira mais
 * nova que a janela, preenche só o trecho que tem). Buraco no meio: sem área.
 */
function areaPath(values: Array<number | null>, s: NiceScale): string {
  const first = values.findIndex((v) => v !== null);
  const last = values.length - 1 - [...values].reverse().findIndex((v) => v !== null);
  if (first < 0 || values.slice(first, last + 1).includes(null)) return "";
  const line = linePath(values, s);
  const base = yAt(Math.max(s.min, 0), s).toFixed(2);
  return `${line} L${xAt(last, values.length).toFixed(2)} ${base} L${xAt(first, values.length).toFixed(2)} ${base} Z`;
}

/**
 * O ponto que não encosta em nenhum outro (a série é uma só, ou o mês vizinho
 * ficou sem dado): a linha não o desenha, então ele leva uma bolinha.
 */
function isIsolated(values: Array<number | null>, index: number): boolean {
  const has = (i: number) => values[i] !== null && values[i] !== undefined;
  return has(index) && !(index > 0 && has(index - 1)) && !(index < values.length - 1 && has(index + 1));
}

/** O último valor que a série tem (a linha pode terminar antes do fim: índice publicado até ontem). */
function lastValue(values: Array<number | null>): number | null {
  for (let i = values.length - 1; i >= 0; i--) {
    const value = values[i];
    if (value !== null && value !== undefined && Number.isFinite(value)) return value;
  }
  return null;
}

/**
 * Linhas em SVG próprio: escala redonda que cabe nos dados, grade discreta, a
 * linha se desenha ao entrar e, ao passar o ponteiro, uma régua vertical
 * mostra o valor de cada série no dia. O desenho é `role="img"` com um resumo;
 * quem lê a tela tem a tabela.
 */
export function LineChart({
  dates,
  series,
  format,
  formatTick,
  label,
  zeroLine = false,
  fromZero = false,
  scale,
  endLabels = false,
  formatDate,
  marks = [],
}: Readonly<LineChartProps>) {
  const [hover, setHover] = useState<number | null>(null);
  const reveal = useId();
  const plot = useElementSize(FALLBACK_SIZE);
  const s = scale ?? scaleOf(series, zeroLine, fromZero);
  const count = dates.length;
  const tickText = (value: number) => (formatTick ? formatTick(value, s.step) : format(value));
  // A série da mensagem é desenhada por último, por cima das outras.
  const layered = [...series].sort((a, b) => LAYER[a.weight ?? "normal"] - LAYER[b.weight ?? "normal"]);

  const onMove = (event: PointerEvent<HTMLDivElement>) => {
    const rect = event.currentTarget.getBoundingClientRect();
    if (rect.width <= 0 || count === 0) return;
    const ratio = Math.min(Math.max((event.clientX - rect.left) / rect.width, 0), 1);
    setHover(Math.round(ratio * (count - 1)));
  };

  const hoverDate = hover === null ? undefined : dates[hover];
  const dateText = (date: string) => (formatDate ? formatDate(date) : isoDay(date, true));
  const left = hover === null ? 0 : (xAt(hover, count) / W) * 100;

  // Os rótulos da ponta: na altura do último valor de cada série, afastados
  // para não se encostarem (em px da altura real do desenho).
  const ends = endLabels
    ? series.flatMap((line) => {
        const value = lastValue(line.values);
        return value === null ? [] : [{ line, value, y: (yAt(value, s) / H) * plot.height }];
      })
    : [];
  const spread = spreadLabels(
    ends.map((end) => end.y),
    LABEL_GAP,
    LABEL_GAP / 2,
    Math.max(plot.height - LABEL_GAP / 2, LABEL_GAP / 2),
  );

  return (
    <div className={`chart${endLabels ? " chart--labels" : ""}`}>
      <div className="chart__axis" aria-hidden="true">
        {s.ticks.map((tick) => (
          <span key={tick} className="chart__tick" style={{ top: `${(yAt(tick, s) / H) * 100}%` }}>
            {tickText(tick)}
          </span>
        ))}
      </div>
      <div
        ref={plot.ref}
        className="chart__plot"
        onPointerMove={onMove}
        onPointerDown={onMove}
        onPointerLeave={() => setHover(null)}
        data-testid="chart-plot"
      >
        <svg // NOSONAR: gráfico em SVG; role="img" com aria-label é o que o nomeia, não há tag nativa equivalente
          viewBox={`0 0 ${W} ${H}`}
          preserveAspectRatio="none"
          role="img"
          aria-label={label}
        >
          <defs>
            {series
              .filter((line) => line.area)
              .map((line) => (
                <linearGradient key={line.key} id={`${reveal}-${line.key}`} x1="0" x2="0" y1="0" y2="1">
                  <stop offset="0%" stopColor={line.color} stopOpacity="0.28" />
                  <stop offset="100%" stopColor={line.color} stopOpacity="0" />
                </linearGradient>
              ))}
            {/* As linhas se revelam da esquerda para a direita por um recorte, não
                por `pathLength`: com `vector-effect: non-scaling-stroke` o Chrome mede
                o tracejado da animação em pixels de tela, e num gráfico mais largo que
                o viewBox a linha ficava cortada no meio (e perdia o próprio tracejado). */}
            <clipPath id={reveal}>
              <motion.rect x={0} y={0} height={H} initial={{ width: 0 }} animate={{ width: W }} transition={SPRING.value} />
            </clipPath>
          </defs>
          {s.ticks.map((tick) =>
            zeroLine && tick === 0 ? null : (
              <line key={tick} className="chart__grid" x1={0} x2={W} y1={yAt(tick, s)} y2={yAt(tick, s)} />
            ),
          )}
          {zeroLine && <line className="chart__zero" x1={0} x2={W} y1={yAt(0, s)} y2={yAt(0, s)} />}
          {layered.map((line) => {
            const d = linePath(line.values, s);
            const area = line.area ? areaPath(line.values, s) : "";
            const lone = count === 1 && line.values[0] !== null && line.values[0] !== undefined;
            return (
              <g key={line.key} data-series={line.key} data-weight={line.weight ?? "normal"} clipPath={`url(#${reveal})`}>
                {area && (
                  <motion.path
                    d={area}
                    fill={`url(#${reveal}-${line.key})`}
                    initial={{ opacity: 0 }}
                    animate={{ opacity: 1 }}
                    transition={{ duration: DURATION.slow }}
                  />
                )}
                {d && !lone && (
                  <path
                    d={d}
                    fill="none"
                    stroke={line.color}
                    strokeWidth={STROKE[line.weight ?? "normal"]}
                    strokeDasharray={line.dash}
                    strokeLinecap="round"
                    strokeLinejoin="round"
                    vectorEffect="non-scaling-stroke"
                  />
                )}
              </g>
            );
          })}
        </svg>
        {marks.map((mark) => (
          <span
            key={mark.key}
            className="chart__mark"
            style={{
              left: `clamp(10px, ${(xAt(mark.index, count) / W) * 100}%, calc(100% - 10px))`,
              top: `${(yAt(mark.value, s) / H) * 100}%`,
              borderColor: mark.color,
            }}
            aria-hidden="true"
          >
            {mark.text}
          </span>
        ))}
        {series.flatMap((line) =>
          line.values.map((value, index) =>
            isIsolated(line.values, index) && value !== null && value !== undefined ? (
              <span
                key={`${line.key}-${index}`}
                className="chart__dot"
                style={{ left: `${(xAt(index, count) / W) * 100}%`, top: `${(yAt(value, s) / H) * 100}%`, background: line.color }}
                aria-hidden="true"
              />
            ) : null,
          ),
        )}
        {hover !== null && hoverDate && (
          <>
            <span className="chart__crosshair" style={{ left: `${left}%` }} aria-hidden="true" />
            {series.map((line) => {
              const value = line.values[hover];
              return value === null || value === undefined ? null : (
                <span
                  key={line.key}
                  className="chart__dot"
                  style={{ left: `${left}%`, top: `${(yAt(value, s) / H) * 100}%`, background: line.color }}
                  aria-hidden="true"
                />
              );
            })}
            <div className={`chart__tooltip${left > 60 ? " is-left" : ""}`} style={{ left: `${left}%` }} aria-hidden="true">
              <strong className="chart__tooltip-date">{dateText(hoverDate)}</strong>
              {series.map((line) => {
                const value = line.values[hover];
                return (
                  <span key={line.key} className="chart__tooltip-row">
                    <span className="chart__swatch" style={{ background: line.color }} />
                    <span>{line.label}</span>
                    <strong>{value === null || value === undefined ? "—" : format(value)}</strong>
                  </span>
                );
              })}
            </div>
          </>
        )}
      </div>
      {endLabels && (
        <div className="chart__ends" aria-hidden="true" data-testid="chart-ends">
          {ends.map((end, index) => (
            <span
              key={end.line.key}
              className={`chart__end${end.line.weight === "focus" ? " is-focus" : ""}`}
              style={{ top: `${spread[index] ?? end.y}px` }}
            >
              <Swatch color={end.line.color} dash={end.line.dash} />
              <span className="chart__end-name">{end.line.label}</span>
              <strong>{format(end.value)}</strong>
            </span>
          ))}
        </div>
      )}
      {count > 0 && (
        <div className="chart__dates" aria-hidden="true">
          <span>{formatDate ? formatDate(dates[0] ?? "") : isoDay(dates[0] ?? "", spansYears(dates[0], dates[count - 1]))}</span>
          {count > 1 && (
            <span>{formatDate ? formatDate(dates[count - 1] ?? "") : isoDay(dates[count - 1] ?? "", spansYears(dates[0], dates[count - 1]))}</span>
          )}
        </div>
      )}
    </div>
  );
}

