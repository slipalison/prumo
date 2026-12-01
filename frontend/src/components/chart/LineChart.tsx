import { motion } from "motion/react";
import { useId, useState, type KeyboardEvent, type PointerEvent } from "react";
import { niceScale, spreadLabels, type NiceScale } from "../../lib/chartScale";
import { isoDay, spansYears } from "../../lib/dates";
import { cx } from "../../lib/cx";
import { chartDraw } from "../../lib/motion";
import { useElementSize } from "../../lib/useElementSize";
import { useEntrance } from "../../lib/useEntrance";
import { ChartTooltip } from "./ChartTooltip";
import { EntranceBoundary } from "./EntranceBoundary";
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
/** A que distância da linha, em px, o ponteiro já aponta a série (ela sobe, as outras recuam). */
const NEAR = 28;
/** A folga do recorte que revela a linha: a ponta arredondada do traço não fica cortada na borda. */
const BLEED = 8;
/** Um id de SVG a partir da chave da série (a chave pode ter espaço ou ponto). */
const safeId = (key: string) => key.replace(/[^\w-]/g, "_");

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
 * A série mais perto do ponteiro na data apontada, se estiver a até `NEAR` px
 * dele (em px da altura real do desenho); longe de todas, nenhuma. Com uma
 * série só não há o que destacar.
 */
function nearestSeries(series: ChartSeries[], index: number, s: NiceScale, pointerY: number, height: number): string | null {
  if (series.length < 2 || height <= 0) return null;
  let nearest: string | null = null;
  let distance = NEAR;
  for (const line of series) {
    const value = line.values[index];
    if (value === null || value === undefined) continue;
    const gap = Math.abs((yAt(value, s) / H) * height - pointerY);
    if (gap < distance) {
      distance = gap;
      nearest = line.key;
    }
  }
  return nearest;
}

/** A série seguinte (ou a anterior) da que está em destaque; passa das pontas para "nenhuma". */
function stepSeries(series: ChartSeries[], current: string | null, step: 1 | -1): string | null {
  if (series.length < 2) return null;
  const at = series.findIndex((line) => line.key === current);
  if (at < 0) return series[step > 0 ? 0 : series.length - 1]?.key ?? null;
  return series[at + step]?.key ?? null;
}

/**
 * Linhas em SVG próprio: escala redonda que cabe nos dados e grade discreta.
 *
 * Movimento (docs/design.md, "Efeitos de gráfico"):
 * - cada linha **se desenha** da esquerda para a direita ao entrar e de novo
 *   quando o período muda; uma série ligada depois se desenha sozinha, sem
 *   redesenhar as que já estavam;
 * - o **rótulo da ponta** chega junto com o fim do traço e desliza quando o
 *   valor muda de altura;
 * - o ponteiro traz a **mira** e o **balão** com o valor de cada série no dia;
 *   perto de uma linha, ela **sobe** (traço mais grosso) e as outras recuam;
 * - no teclado, o desenho é um controle deslizante: ← → andam pelas datas
 *   (Home e End vão às pontas), ↑ ↓ escolhem a série em destaque, e o leitor
 *   de tela ouve a data com o valor de cada série.
 *
 * O desenho é `role="img"` com um resumo; quem lê a tela tem a tabela.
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
  /** A série apontada (pelo ponteiro perto da linha, pelo rótulo da ponta ou por ↑ ↓). */
  const [active, setActive] = useState<string | null>(null);
  const reveal = useId();
  const enter = useEntrance();
  const plot = useElementSize(FALLBACK_SIZE);
  const s = scale ?? scaleOf(series, zeroLine, fromZero);
  const count = dates.length;
  const tickText = (value: number) => (formatTick ? formatTick(value, s.step) : format(value));
  // A série da mensagem é desenhada por último, por cima das outras.
  const layered = [...series].sort((a, b) => LAYER[a.weight ?? "normal"] - LAYER[b.weight ?? "normal"]);
  // Período novo (outras datas): as linhas se desenham de novo.
  const period = `${count}:${dates[0] ?? ""}:${dates[count - 1] ?? ""}`;
  const pointed = series.some((line) => line.key === active) ? active : null;

  const onMove = (event: PointerEvent<HTMLDivElement>) => {
    const rect = event.currentTarget.getBoundingClientRect();
    if (rect.width <= 0 || count === 0) return;
    const ratio = Math.min(Math.max((event.clientX - rect.left) / rect.width, 0), 1);
    const index = Math.round(ratio * (count - 1));
    setHover(index);
    setActive(nearestSeries(series, index, s, event.clientY - rect.top, rect.height));
  };

  const leave = () => {
    setHover(null);
    setActive(null);
  };

  /** ↑ ↓ escolhem a série em destaque (as setas ← → e Home/End são do próprio controle). */
  const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key === "Escape") {
      event.currentTarget.blur();
      return;
    }
    if (event.key !== "ArrowUp" && event.key !== "ArrowDown") return;
    event.preventDefault();
    setActive(stepSeries(series, pointed, event.key === "ArrowDown" ? 1 : -1));
  };

  const hoverDate = hover === null ? undefined : dates[hover];
  const dateText = (date: string) => (formatDate ? formatDate(date) : isoDay(date, true));
  const left = hover === null ? 0 : (xAt(hover, count) / W) * 100;
  const valueAt = (line: ChartSeries, index: number) => {
    const value = line.values[index];
    return value === null || value === undefined ? "—" : format(value);
  };
  const scrubAt = hover ?? count - 1;
  const scrubText = `${dateText(dates[scrubAt] ?? "")}: ${series.map((line) => `${line.label} ${valueAt(line, scrubAt)}`).join("; ")}`;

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
  const stateOf = (key: string) => {
    if (pointed === null) return undefined;
    return pointed === key ? "is-active" : "is-dim";
  };

  return (
    <div className={cx("chart", endLabels && "chart--labels")}>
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
        onPointerLeave={leave}
        onPointerCancel={leave}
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
                <linearGradient key={line.key} id={`${reveal}-fill-${safeId(line.key)}`} x1="0" x2="0" y1="0" y2="1">
                  <stop offset="0%" stopColor={line.color} stopOpacity="0.3" />
                  <stop offset="100%" stopColor={line.color} stopOpacity="0" />
                </linearGradient>
              ))}
            {/* As linhas se revelam da esquerda para a direita por um recorte, não
                por `pathLength`: com `vector-effect: non-scaling-stroke` o Chrome mede
                o tracejado da animação em pixels de tela, e num gráfico mais largo que
                o viewBox a linha ficava cortada no meio (e perdia o próprio tracejado).
                Um recorte por série: a que é ligada depois se desenha sozinha; a chave
                do retângulo é o período, então trocar de período redesenha todas. */}
            <EntranceBoundary>
            {series.map((line) => (
              <clipPath key={line.key} id={`${reveal}-clip-${safeId(line.key)}`}>
                <motion.rect
                  key={period}
                  x={-BLEED}
                  y={-BLEED}
                  height={H + 2 * BLEED}
                  initial={enter({ width: 0 })}
                  animate={{ width: W + 2 * BLEED }}
                  transition={chartDraw()}
                />
              </clipPath>
            ))}
            </EntranceBoundary>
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
            const weight = line.weight ?? "normal";
            return (
              <g
                key={line.key}
                className={cx("chart__series", stateOf(line.key))}
                data-series={line.key}
                data-weight={weight}
                clipPath={`url(#${reveal}-clip-${safeId(line.key)})`}
              >
                {area && <path className="chart__area" d={area} fill={`url(#${reveal}-fill-${safeId(line.key)})`} />}
                {d && !lone && (
                  <path
                    className="chart__line"
                    d={d}
                    fill="none"
                    stroke={line.color}
                    strokeWidth={STROKE[weight] + (pointed === line.key ? 1 : 0)}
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
        {count > 1 && (
          <input
            type="range"
            className="chart__scrub"
            aria-label="Percorrer as datas do gráfico"
            aria-valuetext={scrubText}
            min={0}
            max={count - 1}
            step={1}
            value={scrubAt}
            onChange={(event) => setHover(Number(event.currentTarget.value))}
            onFocus={() => setHover((current) => current ?? count - 1)}
            onBlur={leave}
            onKeyDown={onKeyDown}
          />
        )}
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
                  className={cx("chart__dot", "chart__dot--hover", stateOf(line.key))}
                  style={{ left: `${left}%`, top: `${(yAt(value, s) / H) * 100}%`, background: line.color, color: line.color }}
                  aria-hidden="true"
                />
              );
            })}
            <ChartTooltip
              title={dateText(hoverDate)}
              left={left}
              rows={series.map((line) => ({
                key: line.key,
                label: line.label,
                value: valueAt(line, hover),
                color: line.color,
                dash: line.dash,
                active: pointed === line.key,
              }))}
            />
          </>
        )}
      </div>
      {endLabels && (
        <div key={period} className="chart__ends" aria-hidden="true" data-testid="chart-ends">
          {ends.map((end, index) => (
            <span
              key={end.line.key}
              className={cx("chart__end", end.line.weight === "focus" && "is-focus", stateOf(end.line.key))}
              style={{ transform: `translateY(calc(${spread[index] ?? end.y}px - 50%))` }}
              onPointerEnter={() => setActive(end.line.key)}
              onPointerLeave={() => setActive(null)}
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
