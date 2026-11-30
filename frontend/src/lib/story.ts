/*
 * As peças das frases que contam um número (docs/design.md, "Gráficos e
 * números"): o sentido de uma variação, a palavra da comparação e a razão
 * "x% de". Cada tela monta o próprio título-conclusão com estas peças, e o
 * título é sempre fato ("A carteira rendeu 96% do CDI em 12 meses"), nunca
 * conselho.
 */

export type Direction = "up" | "down" | "flat";

/** O sentido de uma variação; abaixo de `epsilon` (em módulo) é "parada". */
export function direction(value: number | null | undefined, epsilon = 0.005): Direction {
  if (value === null || value === undefined || !Number.isFinite(value) || Math.abs(value) < epsilon) return "flat";
  return value > 0 ? "up" : "down";
}

/** "acima" / "abaixo" / "igual": a palavra da comparação com uma referência. */
export function relationWord(dir: Direction): "acima" | "abaixo" | "igual" {
  if (dir === "up") return "acima";
  if (dir === "down") return "abaixo";
  return "igual";
}

/**
 * Para que lado uma variação é boa: rentabilidade, renda e patrimônio sobem
 * para o bem (`up`); custo, queda e risco, para baixo (`down`); distância da
 * meta não tem lado (`none`: estar acima da meta numa classe não é bom nem
 * ruim, é só o fato).
 */
export type Better = "up" | "down" | "none";

/** O tom de uma variação, pelo lado bom: `good`, `bad` ou `neutral`. A cor só reforça o texto. */
export function tone(dir: Direction, better: Better): "good" | "bad" | "neutral" {
  if (dir === "flat" || better === "none") return "neutral";
  return dir === better ? "good" : "bad";
}

/**
 * `value` como percentual de `reference` ("118% do CDI"). Só quando a
 * referência subiu: com ela parada ou negativa a razão engana, e a tela diz a
 * diferença em vez da razão.
 */
export function percentOf(value: number | null | undefined, reference: number | null | undefined): number | null {
  if (value === null || value === undefined || reference === null || reference === undefined) return null;
  if (!Number.isFinite(value) || !Number.isFinite(reference) || reference <= 0) return null;
  return (value / reference) * 100;
}

/**
 * Quanto `value` rendeu a mais (ou a menos) que `reference` no mesmo período,
 * em %: a diferença composta de docs/desempenho.md, `(1 + a) / (1 + b) − 1`
 * (a mesma do "acima do CDI" que o servidor manda para 12 meses e desde o
 * início). Sem um dos dois, ou com a referência que perdeu tudo, `null`.
 */
export function excessOver(value: number | null | undefined, reference: number | null | undefined): number | null {
  if (value === null || value === undefined || reference === null || reference === undefined) return null;
  const base = 1 + reference / 100;
  if (!Number.isFinite(value) || !Number.isFinite(reference) || base <= 0) return null;
  return ((1 + value / 100) / base - 1) * 100;
}
