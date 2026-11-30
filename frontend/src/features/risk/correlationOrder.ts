/** Um grupo de ativos na junção: a ordem interna e o primeiro ativo (pela ordem de entrada). */
type Cluster = { id: number; order: number[]; first: number };

/**
 * A ordem da matriz de correlação que põe lado a lado os ativos que andam
 * juntos: agrupamento hierárquico pela média (UPGMA) sobre a distância
 * 1 − correlação, lido da esquerda para a direita. Com ela, os grupos viram
 * blocos de tinta forte perto da diagonal (os FIIs entre si, os bancos, o par
 * de cripto), e a matriz mostra quais blocos existem sem precisar ler número a
 * número. Par sem número (poucos pregões em comum) conta como sem relação.
 *
 * Determinística: no empate, junta primeiro o par que vinha antes na ordem de
 * entrada (a do peso), e cada grupo fica na posição do seu primeiro ativo.
 */
export function clusterOrder(values: ReadonlyArray<ReadonlyArray<number | null>>): number[] {
  const n = values.length;
  if (n < 3) return Array.from({ length: n }, (_, i) => i);
  const distance = (i: number, j: number) => {
    if (i === j) return 0;
    const value = values[i]?.[j] ?? values[j]?.[i] ?? null;
    return value === null ? 1 : 1 - Math.max(-1, Math.min(1, value));
  };

  const key = (a: number, b: number) => (a < b ? `${a}:${b}` : `${b}:${a}`);
  const between = new Map<string, number>();
  let active: Cluster[] = Array.from({ length: n }, (_, i) => ({ id: i, order: [i], first: i }));
  for (let i = 0; i < n; i += 1) {
    for (let j = i + 1; j < n; j += 1) between.set(key(i, j), distance(i, j));
  }
  const gap = (a: Cluster, b: Cluster) => between.get(key(a.id, b.id)) ?? 1;

  let nextId = n;
  while (active.length > 1) {
    const pick = closestPair(active, gap);
    if (!pick) break;
    const [a, b] = pick;
    const [left, right] = a.first < b.first ? [a, b] : [b, a];
    const merged: Cluster = { id: nextId, order: joinEnds(left.order, right.order, distance), first: left.first };
    nextId += 1;
    const rest = active.filter((c) => c !== a && c !== b);
    // A distância do grupo novo a cada outro: a média ponderada pelo tamanho (UPGMA).
    for (const c of rest) {
      const d = (gap(a, c) * a.order.length + gap(b, c) * b.order.length) / (a.order.length + b.order.length);
      between.set(key(merged.id, c.id), d);
    }
    active = [...rest, merged].sort((x, y) => x.first - y.first);
  }
  return active[0]?.order ?? [];
}

/**
 * O par de grupos mais próximo; no empate, o que vem primeiro na ordem de
 * entrada. `null` quando não há par.
 */
function closestPair(active: readonly Cluster[], gap: (a: Cluster, b: Cluster) => number): [Cluster, Cluster] | null {
  let pick: [Cluster, Cluster] | null = null;
  let best = Number.POSITIVE_INFINITY;
  for (const [i, a] of active.entries()) {
    for (const b of active.slice(i + 1)) {
      const d = gap(a, b);
      if (d < best - 1e-12) {
        best = d;
        pick = [a, b];
      }
    }
  }
  return pick;
}

/**
 * Junta dois trechos já ordenados (o da esquerda é o do ativo que vinha antes),
 * virando um deles se preciso, para que as pontas que se encostam sejam as
 * mais parecidas.
 */
function joinEnds(left: number[], right: number[], distance: (i: number, j: number) => number): number[] {
  const options: Array<[number[], number[]]> = [
    [left, right],
    [left, [...right].reverse()],
    [[...left].reverse(), right],
    [[...left].reverse(), [...right].reverse()],
  ];
  let best = options[0] ?? [left, right];
  let bestD = Number.POSITIVE_INFINITY;
  for (const option of options) {
    const end = option[0].at(-1);
    const start = option[1][0];
    if (end === undefined || start === undefined) continue;
    const d = distance(end, start);
    if (d < bestD - 1e-12) {
      best = option;
      bestD = d;
    }
  }
  return [...best[0], ...best[1]];
}
