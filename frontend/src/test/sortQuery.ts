import { HttpResponse } from "msw";

/*
 * `sort` e `direction` no banco falso, como o servidor os lê nas rotas que
 * ordenam antes do corte (docs/api.md, "Ordenar no servidor";
 * `domain::sorting` e `http::sorting` no backend):
 * - `direction` é lido primeiro: sentido desconhecido dá 422;
 * - sem `sort`, a ordem de sempre da rota; `direction` sem `sort` dá 422;
 * - chave que a rota (ou a visão pedida) não tem dá 422;
 * - nulo, e valor fora de uma ordem fixa, vão para o fim nos dois sentidos;
 * - empate fica na ordem de entrada (a de sempre da rota);
 * - texto sem acento nem caixa, com números em ordem natural (BOVA9 antes de BOVA11).
 *
 * O 422 é o `validation_failed` do servidor, com o motivo dele em `detail`,
 * palavra por palavra. A rota com `deny_unknown_fields` recusa o parâmetro que
 * não conhece antes de olhar a ordem (`unknownField`).
 */

export type Direction = "asc" | "desc";

/** As chaves da rota e o sentido de cada uma quando `direction` falta. */
export type SortKeys = Readonly<Record<string, Direction>>;

export type SortRequest = { sort: string; direction: Direction };

/** O 422 `validation_failed` do servidor (`ApiError::validation`): o título sem acento, como ele manda. */
export function validationProblem(detail: string) {
  return HttpResponse.json(
    { type: "urn:prumo:error:validation_failed", title: "Dados invalidos", status: 422, code: "validation_failed", detail },
    { status: 422, headers: { "Content-Type": "application/problem+json" } },
  );
}

/** Os nomes de `serde` na mensagem de campo desconhecido: "`a`", "`a` or `b`", "one of `a`, `b`, `c`". */
function oneOf(names: readonly string[]): string {
  const quoted = names.map((name) => `\`${name}\``);
  if (quoted.length === 1) return quoted[0] ?? "";
  if (quoted.length === 2) return quoted.join(" or ");
  return `one of ${quoted.join(", ")}`;
}

/**
 * O motivo do 422 de uma consulta com `deny_unknown_fields` (o `ApiQuery` do
 * servidor), ou `null` se todos os parâmetros são da rota. `fields` são os da
 * consulta, na ordem do `struct`.
 */
export function unknownField(params: URLSearchParams, fields: readonly string[]): string | null {
  const unknown = [...params.keys()].find((name) => !fields.includes(name));
  if (unknown === undefined) return null;
  const expected = fields.length === 0 ? "there are no fields" : `expected ${oneOf(fields)}`;
  return `Failed to deserialize query string: unknown field \`${unknown}\`, ${expected}`;
}

/** A ordem pedida (`null` sem `sort`) ou o motivo do 422, na ordem em que o servidor confere. */
export function readSortQuery(params: URLSearchParams, keys: SortKeys): SortRequest | null | { error: string } {
  const sort = params.get("sort");
  const direction = params.get("direction");
  if (direction !== null && direction !== "asc" && direction !== "desc") return { error: `Valor desconhecido em direction: ${direction}.` };
  if (sort === null) return direction === null ? null : { error: "direction vai junto com sort." };
  const first = keys[sort];
  if (first === undefined) return { error: `Valor desconhecido em sort: ${sort}.` };
  return { sort, direction: direction ?? first };
}

/** A posição de `value` numa ordem fixa (tipo de provento, tipo de movimento); fora dela é sem dado (`null`, no fim). */
export function rankOf<T>(order: readonly T[], value: T): number | null {
  const at = order.indexOf(value);
  return at < 0 ? null : at;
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

export type RouteSortKey<T> = {
  /** O valor que o servidor compara; `null` é sem dado (vai para o fim). */
  value: (item: T) => number | string | null;
  /** O sentido sem `direction`: a primeira direção do tipo da chave. */
  first: Direction;
};

/**
 * A lista de uma rota com teto na ordem pedida, ou o 422 que o servidor
 * devolveria. A consulta da rota tem `deny_unknown_fields`: `others` são os
 * outros parâmetros que ela aceita (filtros, `limit`). Sem `sort`, a lista sai
 * como entrou.
 */
export function orderedByRoute<T>(
  url: URL,
  items: readonly T[],
  keys: Readonly<Record<string, RouteSortKey<T>>>,
  others: readonly string[] = [],
): T[] | Response {
  const unknown = unknownField(url.searchParams, [...others, "sort", "direction"]);
  if (unknown !== null) return validationProblem(unknown);
  const firsts = Object.fromEntries(Object.entries(keys).map(([name, key]) => [name, key.first]));
  const order = readSortQuery(url.searchParams, firsts);
  if (order === null) return [...items];
  if ("error" in order) return validationProblem(order.error);
  const key = keys[order.sort];
  return key ? sortedBy(items, order.direction, key.value) : [...items];
}
