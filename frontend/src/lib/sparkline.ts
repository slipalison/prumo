/** O tamanho do desenho do traço pequeno (`components/chart/Sparkline`), em unidades do viewBox. */
export const SPARKLINE_WIDTH = 160;
export const SPARKLINE_HEIGHT = 28;
/** Folga em volta do traço, para a ponta e a espessura não serem cortadas. */
const PAD = 4;

type Point = { x: number; y: number };

/** Os pontos desenhados, em segmentos contínuos (um `null` fecha o segmento). */
export function sparklineSegments(values: ReadonlyArray<number | null>, baseline?: number): Point[][] {
  const known = values.filter((v): v is number => v !== null && Number.isFinite(v));
  if (known.length < 2) return [];
  const low = Math.min(...known, ...(baseline === undefined ? [] : [baseline]));
  const high = Math.max(...known, ...(baseline === undefined ? [] : [baseline]));
  const span = high - low;
  const step = values.length > 1 ? (SPARKLINE_WIDTH - 2 * PAD) / (values.length - 1) : 0;
  const segments: Point[][] = [];
  let current: Point[] = [];
  values.forEach((value, index) => {
    if (value === null || !Number.isFinite(value)) {
      if (current.length > 0) segments.push(current);
      current = [];
      return;
    }
    // Série sem variação: a linha corre no meio.
    const ratio = span === 0 ? 0.5 : (value - low) / span;
    current.push({ x: PAD + index * step, y: SPARKLINE_HEIGHT - PAD - ratio * (SPARKLINE_HEIGHT - 2 * PAD) });
  });
  if (current.length > 0) segments.push(current);
  return segments;
}

