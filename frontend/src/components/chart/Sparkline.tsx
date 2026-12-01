import { SPARKLINE_HEIGHT as HEIGHT, SPARKLINE_WIDTH as WIDTH, sparklineSegments } from "../../lib/sparkline";

/**
 * O traço pequeno de uma série, sem eixo nem número (docs/design.md, "Gráficos
 * e números"): a linha em cinza (contexto) e a ponta, o valor de hoje, em
 * dourado. É desenho: quem o usa já escreve o número ao lado, então ele fica
 * fora do leitor de tela. `null` num ponto quebra a linha (mês sem dado não
 * ganha ponto inventado); com menos de dois pontos não há traço. Ao entrar, o
 * traço se desenha da esquerda para a direita (`.chart-draw`, por recorte) e a
 * ponta dourada chega por último.
 */

type SparklineProps = {
  values: ReadonlyArray<number | null>;
  /** Um valor que a escala precisa conter (o zero de uma queda desde o pico, por exemplo). */
  baseline?: number;
};

const round = (n: number) => Math.round(n * 10) / 10;

export function Sparkline({ values, baseline }: Readonly<SparklineProps>) {
  const segments = sparklineSegments(values, baseline);
  const end = segments.at(-1)?.at(-1);
  if (!end) return <span className="sparkline sparkline--empty" aria-hidden="true" />;
  return (
    <svg
      className="sparkline chart-draw"
      viewBox={`0 0 ${WIDTH} ${HEIGHT}`}
      width={WIDTH}
      height={HEIGHT}
      aria-hidden="true"
      focusable="false"
    >
      {segments.map((segment) => (
        <polyline
          key={`${segment[0]?.x}`}
          className="sparkline__line"
          fill="none"
          stroke="var(--series-context)"
          strokeWidth="1.5"
          strokeLinecap="round"
          strokeLinejoin="round"
          points={segment.map((p) => `${round(p.x)},${round(p.y)}`).join(" ")}
        />
      ))}
      <circle className="sparkline__end" cx={round(end.x)} cy={round(end.y)} r="3" fill="var(--series-focus)" />
    </svg>
  );
}
