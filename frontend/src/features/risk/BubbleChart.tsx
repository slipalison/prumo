import { useLayoutEffect, useMemo, useRef, useState, type CSSProperties, type KeyboardEvent } from "react";
import { ChartTooltip } from "../../components/chart/ChartTooltip";
import { cx } from "../../lib/cx";
import { staggerIndex } from "../../lib/motion";
import { formatPercent, formatSignedPercent, plural } from "../../lib/format";
import { placeLabels, type Side, type Spot } from "./labels";
import { formatVolatility, niceTicks } from "./riskFormat";

export type Bubble = {
  key: string;
  label: string;
  /** Volatilidade anualizada, em %. */
  x: number;
  /** Retorno no período, em %. */
  y: number;
  /** Peso na carteira, em % (só os ativos; as referências não têm). */
  weight?: number;
  kind: "asset" | "portfolio" | "benchmark";
  /**
   * `true`: destaque, leva o nome sempre; `false`: só ocupa o lugar dele, e o
   * nome aparece no ponteiro; sem valor: leva o nome se achar lugar. A carteira
   * e o Ibovespa sempre levam o nome.
   */
  named?: boolean;
  /** A cor da bolha (a da classe do ativo); sem ela, o cinza de contexto. */
  color?: string;
};

/** Um item da chave de cores, embaixo do desenho (as classes, quando a bolha tem a cor delas). */
export type BubbleKey = { key: string; label: string; color: string };

type BubbleChartProps = {
  bubbles: Bubble[];
  /** Resumo para o leitor de tela; os números estão na tabela por ativo. */
  label: string;
  /**
   * Todos os nomes: quem não cabe colado na bolha ganha um fio até um lugar
   * livre, e o desenho fica mais alto para caber os nomes. Sem isto, só os
   * destaques e as referências levam o nome.
   */
  allNames?: boolean;
  /** A chave das cores das bolhas, quando elas têm cor (a classe). */
  colorKey?: BubbleKey[];
  /**
   * O ativo apontado, quando quem monta o gráfico liga a bolha a outra lista
   * (as partes do risco, a tabela): com `onPoint`, o apontado vem daqui; sem,
   * o gráfico guarda o dele.
   */
  pointed?: string | null;
  onPoint?: (key: string | null) => void;
};

const W = 640;
const H = 280;
const R_MIN = 6;
const R_MAX = 24;
const MARK = 14;

/** O raio pela área: a bolha com o dobro do peso tem o dobro da área. */
function radius(weight: number, largest: number): number {
  if (largest <= 0) return R_MIN;
  return R_MIN + (R_MAX - R_MIN) * Math.sqrt(Math.max(weight, 0) / largest);
}

/** Onde o nome fica, em pixels do desenho, ancorado do lado da marca (ou do fio). */
function freeLabelStyle(spot: Spot): CSSProperties {
  const { box, side } = spot;
  const middle = (box.y0 + box.y1) / 2;
  if (side === "right") return { left: box.x0, top: middle, transform: "translateY(-50%)" };
  if (side === "left") return { left: box.x1, top: middle, transform: "translate(-100%, -50%)" };
  return { left: (box.x0 + box.x1) / 2, top: middle, transform: "translate(-50%, -50%)" };
}

/**
 * Risco × retorno: cada ativo é uma bolha (x = volatilidade anualizada, y =
 * retorno na janela, área = peso na carteira), em cinza de contexto ou na cor
 * da classe; a carteira (losango dourado) e o Ibovespa (quadrado) são as
 * referências, com forma própria além da cor. Com `allNames`, todo ativo leva
 * o nome (com um fio quando ele não cabe colado na bolha); sem, só os
 * destaques e as referências. As bolhas são HTML posicionado sobre a grade em
 * SVG: continuam redondas e com texto legível em qualquer largura. O desenho é
 * `role="img"` com um resumo; quem lê a tela tem a tabela por ativo, com os
 * mesmos números.
 */
export function BubbleChart({ bubbles, label, allNames = false, colorKey, pointed = null, onPoint }: Readonly<BubbleChartProps>) {
  const [own, setOwn] = useState<string | null>(null);
  const hover = onPoint ? pointed : own;
  const setHover = onPoint ?? setOwn;
  const plot = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState<{ width: number; height: number } | null>(null);
  useLayoutEffect(() => {
    const element = plot.current;
    if (!element || typeof ResizeObserver === "undefined") return;
    const measure = () => {
      const rect = element.getBoundingClientRect();
      if (rect.width > 0 && rect.height > 0) setSize({ width: rect.width, height: rect.height });
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  const layout = useMemo(() => arrange(bubbles, size, allNames), [bubbles, size, allNames]);
  if (!layout) return null;
  const { spots, xTicks, yTicks, left, top, diameter, sideOf } = layout;
  const wantsName = (b: Bubble) => b.kind !== "asset" || (allNames ? b.named !== false : b.named === true);
  const unnamed = size ? bubbles.filter((b) => b.kind === "asset" && wantsName(b) && !spots.has(b.key)).length : 0;
  // As bolhas maiores atrás, para as pequenas não sumirem embaixo delas; é também a ordem das setas do teclado.
  const order = [...bubbles].sort((a, b) => (b.weight ?? 0) - (a.weight ?? 0));
  const focused = bubbles.find((b) => b.key === hover);
  const leaders = [...spots.entries()].filter(([, spot]) => spot.leader);
  // Com a medida do desenho, todo nome vai numa camada por cima das bolhas (em
  // pixels, onde o arranjo pôs): uma bolha desenhada depois nunca cobre um nome.
  const overlay = size ? [...spots.entries()] : [];
  const keyAt = order.findIndex((b) => b.key === hover);
  const describe = (b: Bubble) =>
    `${b.label}: volatilidade ${formatVolatility(b.x)}, retorno ${formatSignedPercent(b.y, 2)}${
      b.weight === undefined ? "" : `, peso ${formatPercent(b.weight, 1)}`
    }`;
  const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key === "Escape") {
      setHover(null);
      event.currentTarget.blur();
    }
  };

  return (
    <div className={cx("bubble-chart", allNames && "bubble-chart--tall")}>
      <div className="bubble-chart__y" aria-hidden="true">
        {yTicks.map((tick) => (
          <span key={tick} className="chart__tick" style={{ top: `${top(tick)}%` }}>
            {formatSignedPercent(tick, 0)}
          </span>
        ))}
      </div>
      <div // NOSONAR: bolhas em HTML sobre a grade em SVG; <img> pediria um arquivo, e o role="img" com aria-label é o que as nomeia
        ref={plot}
        className={cx("bubble-chart__plot", focused && "has-active")}
        role="img"
        aria-label={label}
        onPointerLeave={(event) => {
          if (event.pointerType !== "touch") setHover(null);
        }}
        onPointerDown={(event) => {
          // Tocar fora das bolhas fecha o balão.
          if (!(event.target instanceof Element) || !event.target.closest(".bubble")) setHover(null);
        }}
      >
        <svg viewBox={`0 0 ${W} ${H}`} preserveAspectRatio="none" aria-hidden="true">
          {yTicks.map((tick) => (
            <line key={`y${tick}`} className="chart__grid" x1={0} x2={W} y1={(top(tick) / 100) * H} y2={(top(tick) / 100) * H} />
          ))}
          {xTicks.map((tick) => (
            <line key={`x${tick}`} className="chart__grid" x1={(left(tick) / 100) * W} x2={(left(tick) / 100) * W} y1={0} y2={H} />
          ))}
          <line className="chart__zero" x1={0} x2={W} y1={(top(0) / 100) * H} y2={(top(0) / 100) * H} />
        </svg>
        {size && leaders.length > 0 && (
          // Os fios em pixels do desenho (sem esticar): da borda da bolha até o nome.
          <svg className="bubble-chart__leaders" width={size.width} height={size.height} aria-hidden="true">
            {leaders.map(([key, spot]) =>
              spot.leader ? (
                <line
                  key={key}
                  className={cx("chart-fade", hover === key && "is-active")}
                  style={staggerIndex(STAGGER_MAX_INDEX)}
                  x1={spot.leader.x1}
                  y1={spot.leader.y1}
                  x2={spot.leader.x2}
                  y2={spot.leader.y2}
                />
              ) : null,
            )}
          </svg>
        )}
        {order.map((b, index) => {
          const d = diameter(b);
          const spot = spots.get(b.key);
          const hovered = hover === b.key && !spot ? sideOf(b.x) : null;
          // Sem a medida, o nome fica dentro da bolha, do lado que a borda deixa.
          const side = spot && !size ? spot.side : hovered;
          return (
            <span
              key={b.key}
              className={cx(
                "bubble",
                "chart-pop",
                `bubble--${b.kind}`,
                b.named === true && "is-named",
                b.color && "has-color",
                hover === b.key && "is-hover is-active",
              )}
              style={{ left: `${left(b.x)}%`, top: `${top(b.y)}%`, width: d, height: d, ...staggerIndex(index), ...(b.color ? { ["--bubble-color" as string]: b.color } : {}) }}
              onPointerEnter={() => setHover(b.key)}
              onPointerDown={() => setHover(b.key)}
              aria-hidden="true"
              data-key={b.key}
            >
              {side && <span className={cx("bubble__label", `is-${side}`)}>{b.label}</span>}
            </span>
          );
        })}
        {overlay.map(([key, spot]) => {
          const b = bubbles.find((bubble) => bubble.key === key);
          return b ? (
            <span
              key={key}
              className={cx(
                "bubble__label bubble__label--free chart-fade",
                b.kind !== "asset" && "is-reference",
                hover === key && "is-active",
              )}
              style={{ ...freeLabelStyle(spot), ...staggerIndex(STAGGER_MAX_INDEX) }}
              aria-hidden="true"
              data-label-for={key}
            >
              {b.label}
            </span>
          ) : null;
        })}
        {focused && (
          // A âncora leva o balão à altura da bolha; o balão comum (`ChartTooltip`) cuida do lado e do traço.
          <div className="bubble-chart__tip-anchor" style={{ top: `${Math.min(Math.max(top(focused.y), 20), 70)}%` }}>
            <ChartTooltip
              className="bubble-chart__tooltip"
              title={focused.label}
              left={left(focused.x)}
              flip={left(focused.x) > 55}
              rows={[
                { key: "x", label: "Volatilidade", value: formatVolatility(focused.x) },
                { key: "y", label: "Retorno", value: formatSignedPercent(focused.y, 2) },
                ...(focused.weight === undefined ? [] : [{ key: "w", label: "Peso", value: formatPercent(focused.weight, 1) }]),
              ]}
            />
          </div>
        )}
      </div>
      {/* As setas andam pelas bolhas, da de maior peso para a menor (depois a carteira e o Ibovespa); Esc sai. */}
      <input
        type="range"
        className="bubble-chart__scrub"
        min={0}
        max={Math.max(order.length - 1, 0)}
        step={1}
        value={Math.max(keyAt, 0)}
        aria-label="Risco × retorno: ativo por ativo, do maior peso para o menor"
        aria-valuetext={order[Math.max(keyAt, 0)] ? describe(order[Math.max(keyAt, 0)] as Bubble) : undefined}
        onChange={(event) => setHover(order[Number(event.currentTarget.value)]?.key ?? null)}
        onFocus={() => {
          if (keyAt < 0) setHover(order[0]?.key ?? null);
        }}
        onBlur={() => setHover(null)}
        onKeyDown={onKeyDown}
      />
      <div className="bubble-chart__x" aria-hidden="true">
        {xTicks.map((tick) => (
          <span key={tick} className="bubble-chart__xtick" style={{ left: `${left(tick)}%` }}>
            {formatPercent(tick, 0)}
          </span>
        ))}
      </div>
      <span className="bubble-chart__axis-name bubble-chart__axis-name--x" aria-hidden="true">
        Volatilidade ao ano →
      </span>
      {(colorKey?.length || unnamed > 0) && (
        <div className="bubble-chart__foot">
          {colorKey && colorKey.length > 0 && (
            // A chave das cores: a cor da bolha é a classe (o nome do ativo já está no desenho).
            <ul className="bubble-chart__key" aria-label="Cor de cada classe">
              {colorKey.map((item) => (
                <li key={item.key} style={{ ["--bubble-color" as string]: item.color }}>
                  <span className="bubble-chart__key-dot" aria-hidden="true" />
                  {item.label}
                </li>
              ))}
            </ul>
          )}
          {unnamed > 0 && (
            <p className="bubble-chart__unnamed">
              {unnamed} {plural(unnamed, ["nome não coube", "nomes não couberam"])}: aparece no ponteiro e na tabela por ativo.
            </p>
          )}
        </div>
      )}
    </div>
  );
}

/** Os nomes e os fios chegam quando as bolhas já surgiram: o mesmo atraso do fim da cascata. */
const STAGGER_MAX_INDEX = 8;

/**
 * A escala e o arranjo dos nomes, pela medida do desenho. É a conta pesada do
 * gráfico (o `placeLabels` testa cada nome contra os outros): fica fora do
 * desenho, para apontar uma bolha não refazê-la.
 */
function arrange(bubbles: Bubble[], size: { width: number; height: number } | null, allNames: boolean) {
  if (bubbles.length === 0) return null;
  const xs = bubbles.map((b) => b.x);
  const ys = bubbles.map((b) => b.y);
  const xMax = Math.max(...xs) * 1.12 || 1;
  const yLow = Math.min(...ys, 0);
  const yHigh = Math.max(...ys, 0);
  const yPad = (yHigh - yLow) * 0.12 || 1;
  const [y0, y1] = [yLow - yPad, yHigh + yPad];
  const xTicks = niceTicks(0, xMax, 4);
  const yTicks = niceTicks(y0, y1, 4);
  const left = (x: number) => (x / xMax) * 100;
  const top = (y: number) => (1 - (y - y0) / (y1 - y0)) * 100;
  const largest = Math.max(...bubbles.map((b) => b.weight ?? 0));
  const diameter = (b: Bubble) => (b.kind === "asset" ? radius(b.weight ?? 0, largest) * 2 : MARK);
  // Perto da borda direita o nome vai para a esquerda da marca.
  const sideOf = (x: number): Side => (left(x) > 70 ? "left" : "right");
  const wantsName = (b: Bubble) => b.kind !== "asset" || (allNames ? b.named !== false : b.named === true);

  let spots: Map<string, Spot>;
  if (size) {
    const marks = bubbles.map((bubble) => ({
      key: bubble.key,
      label: bubble.label,
      kind: bubble.kind,
      weight: bubble.weight,
      // Sem todos os nomes, quem não é destaque só ocupa o lugar.
      named: bubble.named ?? (allNames ? undefined : false),
      cx: (left(bubble.x) / 100) * size.width,
      cy: (top(bubble.y) / 100) * size.height,
      r: diameter(bubble) / 2,
    }));
    spots = placeLabels(marks, size.width, size.height, { leaders: allNames });
  } else {
    // Sem a medida do desenho (teste, primeira pintura): o nome de quem leva nome, do lado que a borda deixa.
    const empty = { x0: 0, y0: 0, x1: 0, y1: 0 };
    spots = new Map(bubbles.filter(wantsName).map((b) => [b.key, { side: sideOf(b.x), box: empty }]));
  }
  return { spots, xTicks, yTicks, left, top, diameter, sideOf };
}
