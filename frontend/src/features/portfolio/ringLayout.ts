import { classGaps, type ClassGap, type ClassShare } from "./portfolioStory";

/*
 * O desenho dos Anéis do quadro da meta, sem tela nenhuma: a ordem das classes
 * na volta e o trecho de cada uma no anel de fora (a carteira de hoje) e no de
 * dentro (a divisão da meta). As medidas são as do `viewBox` de `RING.size`.
 */

export const RING = {
  size: 144,
  /** O anel de fora, desenhado como traço. */
  outer: { radius: 63.5, thickness: 16 },
  /** O anel de dentro, desenhado como contorno. */
  inner: { from: 42, to: 50.5 },
  /** O vão entre duas classes, medido no arco. */
  gap: 2.5,
} as const;

const CENTER = RING.size / 2;

/** O menor trecho que ainda se vê no anel de fora: a classe de 0,3% continua nele. */
const MIN_ARC = 1.6;

/** Um trecho da volta, em fração dela (0–1), a partir do topo e no sentido do relógio. */
export type Arc = { start: number; end: number };

export type RingRow = ClassGap & { today: Arc; goal: Arc };

/** Onde cada valor começa e termina na volta. Tudo zero: ninguém ocupa nada. */
function arcsOf(values: readonly number[]): Arc[] {
  const total = values.reduce((sum, value) => sum + value, 0);
  let at = 0;
  return values.map((value) => {
    const start = at;
    at += total > 0 ? value / total : 0;
    return { start, end: at };
  });
}

/** As classes na volta, da maior para a menor fatia de hoje; no empate, a de maior meta. */
export function ringRows(classes: readonly ClassShare[]): RingRow[] {
  const rows = classGaps(classes).sort((a, b) => b.current - a.current || b.target - a.target);
  const today = arcsOf(rows.map((row) => row.current));
  const goal = arcsOf(rows.map((row) => row.target));
  const none: Arc = { start: 0, end: 0 };
  return rows.map((row, index) => ({ ...row, today: today[index] ?? none, goal: goal[index] ?? none }));
}

/** A volta inteira do anel de fora, no comprimento do traço. */
export const OUTER_TURN = 2 * Math.PI * RING.outer.radius;

/** O traço de uma classe no anel de fora (`stroke-dasharray` e `-dashoffset`), sem os vãos; sozinha, ela fecha a volta. */
export function outerDash({ start, end }: Arc): { length: number; offset: number } {
  if (end - start > 0.9999) return { length: OUTER_TURN, offset: 0 };
  return { length: Math.max((end - start) * OUTER_TURN - RING.gap, MIN_ARC), offset: -(start * OUTER_TURN + RING.gap / 2) };
}

function point(radius: number, turn: number): string {
  const angle = turn * 2 * Math.PI;
  const x = CENTER + radius * Math.sin(angle);
  const y = CENTER - radius * Math.cos(angle);
  return `${x.toFixed(2)} ${y.toFixed(2)}`;
}

/** O contorno de uma classe no anel de dentro, com o vão igual nas duas bordas; vazio quando não sobra largura. */
export function innerSector({ start, end }: Arc): string {
  const { from, to } = RING.inner;
  const cut = (radius: number) => RING.gap / 2 / (2 * Math.PI * radius);
  if (end - start <= 2 * cut(from)) return "";
  const large = end - start > 0.5 ? 1 : 0;
  const far = `M${point(to, start + cut(to))}A${to} ${to} 0 ${large} 1 ${point(to, end - cut(to))}`;
  const near = `L${point(from, end - cut(from))}A${from} ${from} 0 ${large} 0 ${point(from, start + cut(from))}Z`;
  return far + near;
}
