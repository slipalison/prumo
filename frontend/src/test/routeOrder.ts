import { HttpResponse } from "msw";

/*
 * A ordem das rotas com teto, como o servidor faz (spec de ordenação, § 6.0):
 * `sort` + `direction`, ordenado sobre o conjunto inteiro antes do corte, sem
 * dado no fim nos dois sentidos, empate na ordem de sempre (a da lista que
 * entra) e 422 `validation_failed` para chave, sentido ou parâmetro que a rota
 * não conhece. Sem `sort`, a lista sai como entrou.
 */

export type RouteSortKey<T> = {
  /** O valor que o servidor compara; `null` é sem dado (vai para o fim). */
  value: (item: T) => number | string | null;
  /** O sentido sem `direction`: a primeira direção do tipo da chave. */
  first: "asc" | "desc";
};

// Sem acento nem caixa, com números em ordem natural (BOVA9 antes de BOVA11), como a dobra do servidor.
const collator = new Intl.Collator("pt-BR", { sensitivity: "base", numeric: true });

const invalid = (detail: string) =>
  HttpResponse.json(
    { type: "urn:prumo:error:validation_failed", title: "Dados inválidos", status: 422, code: "validation_failed", detail },
    { status: 422, headers: { "Content-Type": "application/problem+json" } },
  );

function compare(a: number | string | null, b: number | string | null): number {
  if (typeof a === "number" && typeof b === "number") return a - b;
  return collator.compare(String(a), String(b));
}

/**
 * A lista da rota na ordem pedida, ou o 422 que o servidor devolveria.
 * `others` são os outros parâmetros que a rota aceita (filtros, `limit`).
 */
export function orderedByRoute<T>(
  url: URL,
  items: readonly T[],
  keys: Readonly<Record<string, RouteSortKey<T>>>,
  others: readonly string[] = [],
): T[] | Response {
  const known = new Set(["sort", "direction", ...others]);
  for (const name of url.searchParams.keys()) {
    if (!known.has(name)) return invalid(`Parametro desconhecido: ${name}.`);
  }
  const sort = url.searchParams.get("sort");
  const direction = url.searchParams.get("direction");
  if (direction !== null && direction !== "asc" && direction !== "desc") return invalid(`Valor desconhecido em direction: ${direction}.`);
  if (sort === null) return direction === null ? [...items] : invalid("direction sem sort.");
  const key = keys[sort];
  if (!key) return invalid(`Valor desconhecido em sort: ${sort}.`);
  const dir = direction ?? key.first;
  return items
    .map((item) => ({ item, value: key.value(item) }))
    .sort((a, b) => {
      if (a.value === null || b.value === null) return a.value === b.value ? 0 : a.value === null ? 1 : -1;
      const order = compare(a.value, b.value);
      return dir === "asc" ? order : -order;
    })
    .map(({ item }) => item);
}
