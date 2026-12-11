import { HttpResponse } from "msw";

/*
 * `sort` e `direction` no banco falso, como o servidor os lê nas rotas que
 * ordenam antes do corte (docs/api.md; `domain::sorting` no backend): sem
 * `sort`, a ordem de sempre; `direction` sem `sort`, chave ou sentido
 * desconhecidos dão 422 `validation_failed` com o motivo. Nulo vai para o fim
 * nos dois sentidos; empate fica na ordem de entrada (a de sempre da rota).
 */

export type Direction = "asc" | "desc";

/** As chaves da rota e o sentido de cada uma quando `direction` falta. */
export type SortKeys = Readonly<Record<string, Direction>>;

export type SortRequest = { sort: string; direction: Direction };

/** A ordem pedida (`null` sem `sort`) ou o motivo do 422. */
export function readSortQuery(params: URLSearchParams, keys: SortKeys): SortRequest | null | { error: string } {
  const sort = params.get("sort");
  const direction = params.get("direction");
  if (direction !== null && direction !== "asc" && direction !== "desc") return { error: `Valor desconhecido em direction: ${direction}.` };
  if (sort === null) return direction === null ? null : { error: "direction vai junto com sort." };
  const first = keys[sort];
  if (first === undefined) return { error: `Valor desconhecido em sort: ${sort}.` };
  return { sort, direction: direction ?? first };
}

/** O 422 do servidor para `sort` e `direction` que ele não conhece. */
export function sortProblem(detail: string) {
  return HttpResponse.json(
    { code: "validation_failed", title: detail, detail, status: 422 },
    { status: 422, headers: { "Content-Type": "application/problem+json" } },
  );
}

const text = new Intl.Collator("pt-BR", { sensitivity: "base", numeric: true });

/**
 * As linhas na ordem pedida, numa cópia: número e data (ISO) comparados como
 * valor, texto sem acento nem caixa e com números em ordem natural. `null` vai
 * para o fim nos dois sentidos; o empate fica na ordem de entrada.
 */
export function sortedBy<T>(rows: readonly T[], direction: Direction, value: (row: T) => string | number | null): T[] {
  const sign = direction === "asc" ? 1 : -1;
  return rows
    .map((row) => ({ row, key: value(row) }))
    .sort((a, b) => {
      if (a.key === null || b.key === null) {
        if (a.key === b.key) return 0;
        return a.key === null ? 1 : -1;
      }
      if (typeof a.key === "number" && typeof b.key === "number") return sign * (a.key - b.key);
      return sign * text.compare(String(a.key), String(b.key));
    })
    .map((item) => item.row);
}
