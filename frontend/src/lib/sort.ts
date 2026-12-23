/*
 * Ordenar tabelas e listas (docs/design.md, "Ordenar tabelas e listas"): os
 * tipos e as funções puras. Nada aqui lê tela, armazenamento ou relógio; o
 * estado lembrado e o movimento ficam em `useSort.ts` e `useReorderGlide.ts`.
 *
 * As regras, em uma linha cada:
 * - a primeira direção sai do tipo do dado, nunca do que seria "bom";
 * - sem dado vai para o fim nos dois sentidos;
 * - empate mantém a ordem de entrada (a ordem padrão): `Array.prototype.sort` é estável;
 * - texto em pt-BR, sem acento nem caixa, com números em ordem natural;
 * - moedas diferentes não se comparam: reais primeiro, depois as outras pelo código.
 */

/** O tipo do dado de um campo: decide a primeira direção e as frases do sentido. */
export type SortKind = "number" | "text" | "date" | "status" | "ordinal";

export type SortDirection = "asc" | "desc";

/** O dado bruto de um campo, nunca o texto formatado. `null`/`undefined` é "sem dado". */
export type SortValue = number | string | null | undefined;

/** O valor que a ordenação compara (`sortValue`): número, texto ou `null` (sem dado). */
export type ComparableValue = number | string | null;

/** Um campo pelo qual a lista ordena: uma coluna, ou um valor que aparece no cartão. */
export type SortField<T> = {
  /** Estável, em inglês (`value`, `pay_date`): é o que fica lembrado e o que vai ao servidor. */
  key: string;
  /** Como no cabeçalho, por extenso: "Valor", "Preço sobre lucro (P/L)". */
  label: string;
  kind: SortKind;
  /** O dado bruto da linha. Em `status`/`ordinal` com `rank`, o texto que a `rank` lista. */
  value: (row: T) => SortValue;
  /** Só em `date`: data que já passou (lançamento) ou que vem (agenda). Padrão: `past`. */
  when?: "past" | "future";
  /** Só em `status`/`ordinal`: a ordem dos valores (o primeiro vem primeiro). Fora dela conta como sem dado. */
  rank?: readonly string[];
  /** Troca a primeira direção do tipo (raro: o inventário lista quem troca). */
  first?: SortDirection;
  /** Troca as frases do sentido: `[crescente, decrescente]`. */
  phrases?: readonly [asc: string, desc: string];
  /** O começo de cada frase própria, que basta no painel estreito ("Mais longe", de "Mais longe do comum primeiro"). */
  shortPhrases?: readonly [asc: string, desc: string];
  /** Quando a coluna mistura moedas: o código da moeda da linha (§ 2.5 da spec). */
  currency?: (row: T) => string;
};

export type SortOrder = { by: string; dir: SortDirection };

/** A ordem escolhida; `null` é a ordem padrão (e nada fica lembrado). */
export type SortState = SortOrder | null;

type SortSpecBase<T> = {
  /** A chave de armazenamento (`prumo.sort.v1.<id>`): identifica a tabela, não o lugar. */
  id: string;
  /** Os campos na ordem das colunas da tela (é a ordem das opções do "Ordenar por"). */
  fields: readonly SortField<T>[];
};

/**
 * Como uma tabela ou lista ordena. Tem exatamente um dos dois:
 * - `defaultIs` (caso A): a ordem padrão é a de um campo, que aparece ativo;
 * - `defaultLabel` (caso B): a ordem padrão não é de campo nenhum, e tem nome
 *   ("na ordem em que foram cadastrados"), que vira a opção "Padrão: …".
 */
export type SortSpec<T> = SortSpecBase<T> &
  ({ defaultIs: SortOrder; defaultLabel?: never } | { defaultLabel: string; defaultIs?: never });

/** O texto do cabeçalho que avisa, na legenda, que os nomes de coluna ordenam. */
export const SORT_HEADERS_HINT = "Os cabeçalhos com botão ordenam.";

/** O valor da opção "Padrão: …" no `<select>` (caso B). */
export const DEFAULT_CHOICE = "";

// Um só, criado uma vez: "Ação" junto de "acao", BOVA9 antes de BOVA11.
const collator = new Intl.Collator("pt-BR", { sensitivity: "base", numeric: true });

const PHRASES: Record<"number" | "past" | "future" | "text" | "status" | "ordinal", readonly [string, string]> = {
  number: ["Menor primeiro", "Maior primeiro"],
  past: ["Mais antigo primeiro", "Mais recente primeiro"],
  future: ["Mais próximo primeiro", "Mais distante primeiro"],
  text: ["De A a Z", "De Z a A"],
  status: ["Pede atenção primeiro", "Pede atenção por último"],
  ordinal: ["Na ordem do Prumo", "Na ordem inversa"],
};

/**
 * A frase curta do botão de sentido em painel estreito: o comparativo, que ao
 * lado da seta e do campo já diz a ordem ("↓ Maior", "↑ Mais próximo"). Só os
 * tipos cuja frase é "comparativo + primeiro"; o resto não encurta.
 */
const SHORT: Partial<Record<keyof typeof PHRASES, readonly [string, string]>> = {
  number: ["Menor", "Maior"],
  past: ["Mais antigo", "Mais recente"],
  future: ["Mais próximo", "Mais distante"],
};

/** "Maior primeiro" → "maior primeiro": a frase no meio de outra. Sigla fica como está ("P/L", "DY 12m"). */
export function lowerFirst(text: string): string {
  const second = text.charAt(1);
  if (second === "" || second.toLowerCase() !== second || second.toUpperCase() === second) return text;
  return text.charAt(0).toLowerCase() + text.slice(1);
}

export function fieldOf<T>(spec: SortSpec<T>, by: string): SortField<T> | undefined {
  return spec.fields.find((field) => field.key === by);
}

/** A primeira direção de um campo: número e data passada do maior/mais recente; o resto, crescente. */
export function firstDirection(field: Pick<SortField<unknown>, "kind" | "when" | "first">): SortDirection {
  if (field.first) return field.first;
  if (field.kind === "number") return "desc";
  if (field.kind === "date") return field.when === "future" ? "asc" : "desc";
  return "asc";
}

/** O item do par que vale no sentido: o primeiro no crescente, o segundo no decrescente. */
function byDirection<V>(pair: readonly [V, V], dir: SortDirection): V {
  return dir === "asc" ? pair[0] : pair[1];
}

/** A chave das frases de um campo: a data se divide em passada (o padrão) e futura. */
function phraseKey(field: Pick<SortField<unknown>, "kind" | "when">): keyof typeof PHRASES {
  if (field.kind !== "date") return field.kind;
  return field.when === "future" ? "future" : "past";
}

/** A frase do sentido, com maiúscula ("Maior primeiro", "De A a Z", "Mais próximo primeiro"). */
export function directionPhrase(field: Pick<SortField<unknown>, "kind" | "when" | "phrases">, dir: SortDirection): string {
  return byDirection(field.phrases ?? PHRASES[phraseKey(field)], dir);
}

/**
 * A frase do sentido em duas partes, `[curta, resto]`, com `curta + resto` =
 * `directionPhrase`: no painel estreito o botão mostra só a curta ("Maior"),
 * e o nome acessível continua com a frase inteira. Frase própria do campo
 * (`phrases`) encurta pela `shortPhrases` dela; sem ela, e nos tipos sem
 * comparativo, não encurta (o resto é vazio).
 */
export function directionParts(field: Pick<SortField<unknown>, "kind" | "when" | "phrases" | "shortPhrases">, dir: SortDirection): readonly [string, string] {
  const phrase = directionPhrase(field, dir);
  const short = field.phrases ? field.shortPhrases : SHORT[phraseKey(field)];
  const lead = short ? byDirection(short, dir) : undefined;
  return lead && phrase.startsWith(lead) ? [lead, phrase.slice(lead.length)] : [phrase, ""];
}

/** O `aria-sort` da coluna ativa: o sentido dos valores descendo a coluna (na `rank`, em estado e ordinal). */
export function ariaSortOf(dir: SortDirection): "ascending" | "descending" {
  return dir === "asc" ? "ascending" : "descending";
}

/** A ordem em vigor: a escolhida ou, no caso A, a do campo padrão. `null` só na ordem padrão do caso B. */
export function effectiveOrder<T>(spec: SortSpec<T>, state: SortState): SortOrder | null {
  return state ?? spec.defaultIs ?? null;
}

function sameOrder(a: SortState, b: SortState | undefined): boolean {
  if (!a || !b) return a === b;
  return a.by === b.by && a.dir === b.dir;
}

/** Igualdade de duas ordens (`null` com `null`). */
export function sameSortState(a: SortState, b: SortState): boolean {
  return sameOrder(a, b);
}

/**
 * A ordem como fica guardada: igual ao padrão (caso A) vira `null`, e campo que
 * não existe nesta tabela também (a coluna pode só estar ausente agora).
 */
export function normalizeState<T>(spec: SortSpec<T>, state: SortState): SortState {
  if (!state || !fieldOf(spec, state.by)) return null;
  return sameOrder(state, spec.defaultIs) ? null : state;
}

/**
 * O clique no cabeçalho: coluna inativa ordena na primeira direção do campo (a
 * coluna do padrão, na direção padrão); a ativa inverte. Nunca volta sozinho
 * ao padrão do caso B: são só dois estados.
 */
export function stateAfterToggle<T>(spec: SortSpec<T>, state: SortState, by: string): SortState {
  const field = fieldOf(spec, by);
  if (!field) return state;
  const current = effectiveOrder(spec, state);
  if (current?.by === by) return normalizeState(spec, { by, dir: current.dir === "asc" ? "desc" : "asc" });
  const dir = spec.defaultIs?.by === by ? spec.defaultIs.dir : firstDirection(field);
  return normalizeState(spec, { by, dir });
}

/** A escolha no "Ordenar por": "Padrão: …" (ou o campo marcado "(padrão)") volta ao padrão; outro campo, na primeira direção. */
export function stateAfterChoose<T>(spec: SortSpec<T>, by: string): SortState {
  if (by === DEFAULT_CHOICE || spec.defaultIs?.by === by) return null;
  const field = fieldOf(spec, by);
  return field ? normalizeState(spec, { by, dir: firstDirection(field) }) : null;
}

/** O botão de sentido: inverte a ordem em vigor. Na ordem padrão do caso B ele nem aparece. */
export function stateAfterFlip<T>(spec: SortSpec<T>, state: SortState): SortState {
  const current = effectiveOrder(spec, state);
  if (!current) return state;
  return normalizeState(spec, { by: current.by, dir: current.dir === "asc" ? "desc" : "asc" });
}

/**
 * O valor que a ordenação compara: número finito, texto não vazio ou, com
 * `rank`, a posição nela. Qualquer outra coisa é "sem dado".
 */
export function sortValue<T>(field: SortField<T>, row: T): ComparableValue {
  const raw = field.value(row);
  if (raw === null || raw === undefined) return null;
  if (field.rank) {
    const at = field.rank.indexOf(String(raw));
    return at < 0 ? null : at;
  }
  if (typeof raw === "number") return Number.isFinite(raw) ? raw : null;
  return raw.trim() === "" ? null : raw;
}

/**
 * Compara dois valores já tirados da linha (`sortValue`). Sem dado vai para o
 * fim nos dois sentidos; dois sem dado empatam (a ordem de entrada decide).
 * Data é o ISO, comparado como texto; texto, pelo `Intl.Collator` pt-BR.
 */
export function compareValues(a: ComparableValue, b: ComparableValue, dir: SortDirection, kind: SortKind = "number"): number {
  if (a === null || b === null) {
    if (a === b) return 0;
    return a === null ? 1 : -1;
  }
  let order: number;
  if (typeof a === "number" && typeof b === "number") order = a - b;
  else if (kind === "date") order = String(a) < String(b) ? -1 : Number(String(a) > String(b));
  else order = collator.compare(String(a), String(b));
  return dir === "asc" ? order : -order;
}

/** Reais primeiro; as outras moedas pelo código, de A a Z. */
function compareCurrency(a: string, b: string): number {
  if (a === b) return 0;
  if (a === "BRL") return -1;
  if (b === "BRL") return 1;
  return a < b ? -1 : 1;
}

/**
 * As linhas na ordem pedida, numa cópia. `rows` chega na ordem padrão: é ela
 * que desempata, sem critério escondido. Na ordem padrão do caso B, a cópia
 * sai como entrou.
 */
export function sortRows<T>(rows: readonly T[], spec: SortSpec<T>, state: SortState): T[] {
  const order = effectiveOrder(spec, state);
  const field = order ? fieldOf(spec, order.by) : undefined;
  if (!order || !field) return [...rows];
  const decorated = rows.map((row) => ({ row, value: sortValue(field, row), currency: field.currency?.(row) }));
  decorated.sort((a, b) => {
    if (a.value !== null && b.value !== null && a.currency !== undefined && b.currency !== undefined) {
      const byCurrency = compareCurrency(a.currency, b.currency);
      if (byCurrency !== 0) return byCurrency;
    }
    return compareValues(a.value, b.value, order.dir, field.kind);
  });
  return decorated.map((item) => item.row);
}

/** O texto da opção de um campo no "Ordenar por": o campo do padrão (caso A) leva " (padrão)". */
export function optionLabel<T>(spec: SortSpec<T>, field: SortField<T>): string {
  return spec.defaultIs?.by === field.key ? `${field.label} (padrão)` : field.label;
}

/** O texto da opção da ordem padrão do caso B: "Padrão: na ordem em que foram cadastrados". */
export function defaultOptionLabel<T>(spec: SortSpec<T>): string {
  return `Padrão: ${spec.defaultLabel ?? ""}`;
}

function sentence<T>(spec: SortSpec<T>, state: SortState, ordered: string): string {
  const order = effectiveOrder(spec, state);
  const field = order ? fieldOf(spec, order.by) : undefined;
  if (!order || !field) return `Na ordem padrão: ${spec.defaultLabel ?? ""}.`;
  return `${ordered} por ${field.label}, ${lowerFirst(directionPhrase(field, order.dir))}.`;
}

/**
 * A frase da legenda de uma tabela: "Ordenada por Valor, maior primeiro." ou
 * "Na ordem padrão: pela distância da meta.". A `DataTable` soma
 * `SORT_HEADERS_HINT` depois.
 */
export function orderSentence<T>(spec: SortSpec<T>, state: SortState): string {
  return sentence(spec, state, "Ordenada");
}

/**
 * O que a legenda (`<caption>`) de uma tabela que ordena ganha no fim, só para
 * o leitor de tela: a frase da ordem e o aviso de que os cabeçalhos ordenam.
 * A legenda que não fecha a frase ganha o ponto antes ("Ativos seguidos.
 * Ordenada por Preço, …"): sem ele, o leitor emenda as duas numa frase só.
 * Quem escreve é o `SortCaption` (e a `DataTable`, por ele).
 */
export function captionOrder<T>(caption: string, spec: SortSpec<T>, state: SortState): string {
  const closed = /[.!?…]$/.test(caption.trim());
  return `${closed ? "" : "."} ${orderSentence(spec, state)} ${SORT_HEADERS_HINT}`;
}

/** A frase da região de status, dita uma vez a cada mudança: "Ordenado por Valor, maior primeiro.". */
export function statusSentence<T>(spec: SortSpec<T>, state: SortState): string {
  return sentence(spec, state, "Ordenado");
}

/**
 * A ordem num pedaço de frase, para o subtítulo de um painel: "por Peso, maior
 * primeiro" ou "na ordem padrão: pela distância da meta".
 */
export function orderPhrase<T>(spec: SortSpec<T>, state: SortState): string {
  const order = effectiveOrder(spec, state);
  const field = order ? fieldOf(spec, order.by) : undefined;
  if (!order || !field) return `na ordem padrão: ${spec.defaultLabel ?? ""}`;
  return `por ${field.label}, ${lowerFirst(directionPhrase(field, order.dir))}`;
}

/** Os parâmetros da lista ordenada no servidor (§ 6.0): sempre os dois, inclusive na ordem padrão. */
export function orderParams<T>(spec: SortSpec<T>, state: SortState): { sort: string; direction: SortDirection } | null {
  const order = effectiveOrder(spec, state);
  return order ? { sort: order.by, direction: order.dir } : null;
}

/** A chave curta de uma ordem, para comparar e para chave de consulta: `value:desc`, ou "" no padrão do caso B. */
export function orderKey(order: SortState): string {
  return order ? `${order.by}:${order.dir}` : "";
}
