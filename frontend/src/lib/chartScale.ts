/*
 * A escala dos gráficos (docs/design.md, "Gráficos e números"). Todo gráfico
 * do Prumo marca o eixo em números redondos (0, 5, 10, 15 — nunca 6,6 ou
 * 14,4), e o zero entra na escala quando o desenho pede (barras sempre;
 * rentabilidade e variação, para o "acima/abaixo de zero" ficar à vista).
 */

import { formatSignedPercent } from "./format";

export type NiceScale = {
  /** O piso da escala: a primeira marca. */
  min: number;
  /** O teto da escala: a última marca. */
  max: number;
  /** As marcas, do piso ao teto, em passos iguais e redondos. */
  ticks: number[];
  /** O passo entre duas marcas. */
  step: number;
};

type NiceOptions = {
  /** O zero entra na escala (barras, rentabilidade, variação). */
  includeZero?: boolean;
  /** Quantas marcas, mais ou menos: o passo redondo decide o número exato. */
  count?: number;
};

/** O passo "redondo" mais próximo de `raw`: 1, 2, 2,5 ou 5 vezes uma potência de dez. */
function niceStep(raw: number): number {
  const power = 10 ** Math.floor(Math.log10(raw));
  const fraction = raw / power;
  if (fraction < 1.5) return power;
  if (fraction < 2.25) return 2 * power;
  if (fraction < 3.5) return 2.5 * power;
  if (fraction < 7.5) return 5 * power;
  return 10 * power;
}

/** Quantas casas decimais o passo pede para as marcas não se repetirem (5 → 0; 2,5 → 1; 0,25 → 2). */
export function tickDigits(step: number): number {
  if (!Number.isFinite(step) || step <= 0) return 0;
  for (let digits = 0; digits <= 6; digits++) {
    const scaled = step * 10 ** digits;
    if (Math.abs(scaled - Math.round(scaled)) < 1e-9) return digits;
  }
  return 6;
}

/**
 * A escala redonda que cobre os valores: o piso e o teto caem em marcas, e as
 * marcas andam em passos de 1, 2, 2,5 ou 5 vezes uma potência de dez. Sem
 * valor nenhum, a escala é de 0 a 1.
 */
export function niceScale(values: readonly number[], { includeZero = false, count = 4 }: NiceOptions = {}): NiceScale {
  const finite = values.filter((v) => Number.isFinite(v));
  if (includeZero) finite.push(0);
  if (finite.length === 0) return { min: 0, max: 1, ticks: [0, 1], step: 1 };
  let low = Math.min(...finite);
  let high = Math.max(...finite);
  if (high - low < 1e-9) {
    // Uma linha reta: abre um pouco em volta do valor (ou em volta do zero).
    const pad = Math.abs(high) * 0.1 || 1;
    low = includeZero && low >= 0 ? low : low - pad;
    high += pad;
  }
  const step = niceStep((high - low) / Math.max(count - 1, 1));
  const digits = tickDigits(step);
  const round = (v: number) => Number(v.toFixed(digits));
  const min = round(Math.floor(low / step + 1e-9) * step);
  const max = round(Math.ceil(high / step - 1e-9) * step);
  const ticks: number[] = [];
  for (let v = min; v <= max + step / 2; v += step) ticks.push(round(v));
  return { min, max, ticks, step };
}

/**
 * Afasta rótulos que se encostariam (os nomes na ponta das linhas): cada um
 * fica o mais perto possível da própria posição, com pelo menos `gap` entre
 * dois vizinhos, dentro de `[low, high]`. Devolve as posições na ordem de
 * entrada.
 */
export function spreadLabels(positions: readonly number[], gap: number, low: number, high: number): number[] {
  const order = positions.map((position, index) => ({ position, index })).sort((a, b) => a.position - b.position);
  const placed = order.map((item) => Math.min(Math.max(item.position, low), high));
  // Desce quem encosta no de cima…
  for (let i = 1; i < placed.length; i++) {
    const previous = placed[i - 1] ?? low;
    if ((placed[i] ?? 0) < previous + gap) placed[i] = previous + gap;
  }
  // …e, se o último passou do fim, sobe a fila de baixo para cima.
  const last = placed.length - 1;
  if (last >= 0 && (placed[last] ?? 0) > high) {
    placed[last] = high;
    for (let i = last - 1; i >= 0; i--) {
      const next = placed[i + 1] ?? high;
      if ((placed[i] ?? 0) > next - gap) placed[i] = next - gap;
    }
  }
  const result = new Array<number>(positions.length);
  order.forEach((item, rank) => {
    result[item.index] = placed[rank] ?? item.position;
  });
  return result;
}

/** A marca de um eixo de rentabilidade: `+5%`, `−2,5%`, `0%`, com as casas que o passo pede. */
export function signedPercentTick(value: number, step: number): string {
  return formatSignedPercent(value, Math.min(tickDigits(step), 2));
}
