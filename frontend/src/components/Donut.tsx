import { motion } from "motion/react";
import { useId, type ReactNode } from "react";
import { cx } from "../lib/cx";
import { chartDraw, SPRING } from "../lib/motion";
import { useEntrance } from "../lib/useEntrance";
import { EntranceBoundary } from "./chart/EntranceBoundary";

export type DonutSegment = {
  key: string;
  value: number;
  color: string;
  label: string;
};

type DonutProps = {
  segments: DonutSegment[];
  /** Descrição para leitor de tela ("Carteira por classe: …"). */
  label: string;
  size?: number;
  thickness?: number;
  /**
   * A fatia apontada por quem está ao lado (a linha da lista, o item da
   * legenda): ela fica como está e as outras recuam. Sem isto, o ponteiro
   * sobre a própria rosca faz o mesmo.
   */
  active?: string | null;
  children?: ReactNode;
};

const GAP = 3;

/**
 * Rosca em SVG (docs/design.md, "Efeitos de gráfico"). Ao entrar, a rosca
 * **varre**: uma máscara abre o anel no sentido do relógio, a partir do topo,
 * e revela as fatias na ordem em que se leem. Quando os valores mudam (antes →
 * depois do aporte), cada arco escorrega para a posição nova. No ponteiro, a
 * fatia apontada engrossa e as outras recuam.
 */
export function Donut({ segments, label, size = 220, thickness = 18, active = null, children }: Readonly<DonutProps>) {
  const sweep = useId();
  const radius = (size - thickness) / 2;
  const circumference = 2 * Math.PI * radius;
  const visible = segments.filter((s) => s.value > 0);
  const total = visible.reduce((acc, s) => acc + s.value, 0);
  const gap = visible.length > 1 ? GAP : 0;
  const enter = useEntrance();

  let start = 0;
  const arcs = visible.map((segment) => {
    const length = total > 0 ? (segment.value / total) * circumference : 0;
    const arc = { segment, dash: Math.max(length - gap, 0.001), offset: -start };
    start += length;
    return arc;
  });

  return (
    <figure className="donut" style={{ width: size, height: size, ["--donut-thickness" as string]: `${thickness}px` }}>
      <svg // NOSONAR: SVG em linha e animado, com nome; não vira <img>
        width={size}
        height={size}
        viewBox={`0 0 ${size} ${size}`}
        role="img"
        aria-label={label}
      >
        <defs>
          {/* A varredura da entrada: um anel branco que se abre do topo, no sentido do
              relógio, por cima de todas as fatias (com folga para a fatia que engrossa). */}
          <EntranceBoundary>
          <mask id={sweep} maskUnits="userSpaceOnUse" x={0} y={0} width={size} height={size}>
            <motion.circle
              cx={size / 2}
              cy={size / 2}
              r={radius}
              fill="none"
              stroke="#fff"
              strokeWidth={thickness + 8}
              initial={enter({ strokeDasharray: `0 ${circumference}` })}
              animate={{ strokeDasharray: `${circumference} ${circumference}` }}
              transition={chartDraw()}
            />
          </mask>
          </EntranceBoundary>
        </defs>
        <g transform={`rotate(-90 ${size / 2} ${size / 2})`}>
          <circle
            className="donut__track"
            cx={size / 2}
            cy={size / 2}
            r={radius}
            strokeWidth={thickness}
            fill="none"
          />
          <g className="chart-marks" mask={`url(#${sweep})`}>
            {arcs.map(({ segment, dash, offset }) => (
              <motion.circle
                key={segment.key}
                className={cx("donut__arc", "chart-mark", active === segment.key && "is-active")}
                data-segment={segment.key}
                cx={size / 2}
                cy={size / 2}
                r={radius}
                fill="none"
                stroke={segment.color}
                strokeWidth={thickness}
                strokeLinecap="round"
                initial={false}
                animate={{ strokeDasharray: `${dash} ${circumference}`, strokeDashoffset: offset }}
                transition={SPRING.value}
              />
            ))}
          </g>
        </g>
      </svg>
      {children && <div className="donut__center">{children}</div>}
    </figure>
  );
}
