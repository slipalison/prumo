import { useCallback, useEffect, useState, useSyncExternalStore } from "react";
import {
  ariaSortOf,
  effectiveOrder,
  fieldOf,
  normalizeState,
  sameSortState,
  sortRows,
  sortValue,
  stateAfterChoose,
  stateAfterFlip,
  stateAfterToggle,
  statusSentence,
  type SortOrder,
  type SortSpec,
  type SortState,
} from "./sort";
import { legacySortFor, parseStoredSort, prepareStoredSort, readRawSort, subscribeSort, writeStoredSort } from "./sortStore";
import { captureReorder } from "./useReorderGlide";

export type SortOptions = {
  /**
   * Quantas linhas a lista tem **sem filtro**. Com menos de duas não há o que
   * ordenar: sem setas nem "Ordenar por" (e o controle não pisca enquanto a
   * pessoa filtra, porque a conta é sem filtro).
   */
  count: number;
  /**
   * A lista é ordenada no servidor, antes do corte (§ 6.5 da spec): o controle
   * mostra a ordem nova no clique, a lista anterior fica (um tom abaixo) até a
   * nova chegar, e só então a ordem é lembrada e anunciada. Ligue com
   * `useServerSort(sort, query)` logo depois da consulta.
   */
  server?: boolean;
  /**
   * Chamado a cada gesto da pessoa (cabeçalho, "Ordenar por", sentido, volta
   * ao padrão, ordem pronta, "Tentar de novo"), antes de a ordem mudar; nunca
   * ao abrir a tela nem quando a lista do servidor chega ou falha. A Cesta
   * volta à primeira página: a página 3 de outra ordem é outra lista.
   */
  onGesture?: (next: SortState) => void;
};

/** O estado de ordenação de uma tabela ou lista, e os gestos que o mudam. */
export type SortControl<T> = {
  spec: SortSpec<T>;
  /** Há o que ordenar (duas linhas ou mais sem filtro): sem isto, nada de setas nem "Ordenar por". */
  enabled: boolean;
  /** A ordem que os controles mostram (`null` = padrão). No servidor, a pedida, já no clique. */
  state: SortState;
  /** A ordem em vigor (`state` ou o campo padrão do caso A); `null` só no padrão do caso B. */
  order: SortOrder | null;
  /** A ordem da lista que está na tela. No local é `state`; no servidor, a última que chegou. */
  displayed: SortState;
  /** Clique no cabeçalho do campo `by`. */
  toggle: (by: string) => void;
  /** Escolha no "Ordenar por" (`DEFAULT_CHOICE` volta ao padrão). */
  choose: (by: string) => void;
  /** O botão de sentido. */
  flip: () => void;
  /** Volta à ordem padrão (e apaga a lembrada). */
  reset: () => void;
  /** Uma ordem pronta (o filtro guardado do Rastreador traz a dele); `null` é a padrão. */
  set: (next: SortState) => void;
  /** Servidor: a ordem nova foi pedida e a lista dela ainda não chegou. */
  pending: boolean;
  /** Servidor: a última ordem pedida falhou; o "Ordenar por" mostra "Não deu para ordenar agora.". */
  failed: boolean;
  /** Servidor: pede de novo a ordem que falhou. */
  retry: () => void;
  /** A frase da região de status: vazia ao abrir, e uma a cada mudança feita pela pessoa. */
  announcement: string;
  /** Uso do `useServerSort`: a lista da ordem pedida chegou. */
  settle: () => void;
  /** Uso do `useServerSort`: a lista da ordem pedida falhou. */
  fail: () => void;
};

/**
 * O estado de ordenação de uma tabela ou lista (docs/design.md, "Ordenar
 * tabelas e listas"): lê e grava `prumo.sort.v1.<spec.id>`, traduz a escolha
 * antiga (`prumo.view.…`), e dá os gestos — `toggle` (cabeçalho), `choose`
 * ("Ordenar por"), `flip` (sentido), `reset`.
 *
 * Lida com a escolha guardada como a spec manda: JSON inválido apaga a chave;
 * campo que não existe agora abre no padrão sem apagar (a coluna pode voltar);
 * armazenamento bloqueado ordena na sessão. Duas listas com o mesmo `id` na
 * mesma tela dividem a ordem (o armazenamento avisa as duas).
 *
 * `spec` pode ser montado a cada render (os campos dependem do dado); só o
 * `spec.id` precisa ser estável.
 */
export function useSort<T>(spec: SortSpec<T>, options: SortOptions): SortControl<T> {
  const { id } = spec;
  const server = options.server === true;
  // Uma vez por tabela (e por `id`), depois de montar: a escolha antiga vira a nova e a corrompida
  // sai. O render só lê: a escolha antiga já traduzida vale desde o primeiro quadro.
  useEffect(() => {
    prepareStoredSort(id);
  }, [id]);
  const raw = useSyncExternalStore(
    useCallback((listener: () => void) => subscribeSort(id, listener), [id]),
    () => readRawSort(id) ?? legacySortFor(id),
  );
  const parsed = parseStoredSort(raw);
  const stored = normalizeState(spec, parsed === "corrupt" ? null : parsed);

  // Servidor: a ordem pedida que ainda não chegou (`undefined`: nada pendente) e a que falhou.
  // Presas ao `id`: trocar de tabela (Ações → FIIs no Rastreador) não leva o pedido de uma para a outra.
  const [local, setLocal] = useState<{ id: string; requested?: SortState; failed?: SortState }>({ id });
  const [announcement, setAnnouncement] = useState("");
  const requested = local.id === id ? local.requested : undefined;
  const failedState = local.id === id ? local.failed : undefined;
  const setRequested = (next: SortState | undefined) => setLocal((current) => ({ ...(current.id === id ? current : { id }), requested: next }));
  const setFailedState = (next: SortState | undefined) => setLocal((current) => ({ ...(current.id === id ? current : { id }), failed: next }));

  const state = requested === undefined ? stored : normalizeState(spec, requested);
  const pending = server && requested !== undefined && !sameSortState(state, stored);

  const apply = (next: SortState) => {
    options.onGesture?.(next);
    captureReorder(id);
    if (server) {
      setFailedState(undefined);
      setRequested(sameSortState(next, stored) ? undefined : next);
      if (sameSortState(next, stored)) setAnnouncement(statusSentence(spec, next));
      return;
    }
    writeStoredSort(id, next);
    setAnnouncement(statusSentence(spec, next));
  };

  return {
    spec,
    enabled: options.count >= 2,
    state,
    order: effectiveOrder(spec, state),
    displayed: server ? stored : state,
    toggle: (by) => apply(stateAfterToggle(spec, state, by)),
    choose: (by) => apply(stateAfterChoose(spec, by)),
    flip: () => apply(stateAfterFlip(spec, state)),
    reset: () => apply(null),
    set: (next) => apply(normalizeState(spec, next)),
    pending,
    failed: failedState !== undefined,
    retry: () => {
      if (failedState === undefined) return;
      apply(failedState);
    },
    announcement,
    settle: () => {
      if (!pending) return;
      writeStoredSort(id, state);
      setRequested(undefined);
      setAnnouncement(statusSentence(spec, state));
    },
    fail: () => {
      if (!pending) return;
      setFailedState(state);
      setRequested(undefined);
    },
  };
}

/**
 * O `aria-sort` de um `<th>` de tabela própria (a `DataTable` já põe o dela):
 * só na coluna ativa, nunca `none` nas outras.
 */
export function ariaSortFor<T>(sort: SortControl<T> | undefined, key: string): "ascending" | "descending" | undefined {
  return sort?.enabled && sort.order?.by === key ? ariaSortOf(sort.order.dir) : undefined;
}

/**
 * A mesma ordem, com a contagem sem filtro que só chega com a resposta do
 * servidor (o Rastreador pede a lista já na ordem, então o `useSort` vem antes
 * da consulta): `withCount(sort, data?.facets.universe ?? 0)`.
 */
export function withCount<T>(control: SortControl<T>, count: number): SortControl<T> {
  return { ...control, enabled: count >= 2 };
}

/**
 * A mesma ordem lida pelos campos de uma das tabelas que a dividem: o "Ordenar
 * por" único das seis janelas usa os campos de todas as faixas, e cada tabela
 * lê a ordem pelos seus (os nomes das colunas dela, na legenda e no
 * `aria-sort`). Campo que a tabela não tem a deixa no padrão. Os gestos são
 * os do controle dividido.
 */
export function withSpec<T>(control: SortControl<T>, spec: SortSpec<T>): SortControl<T> {
  const state = normalizeState(spec, control.state);
  return { ...control, spec, state, order: effectiveOrder(spec, state) };
}

/** O que o `useServerSort` lê da consulta (o resultado do `useQuery`, com `placeholderData: keepPreviousData`). */
export type ServerSortQuery = { isSuccess: boolean; isError: boolean; isPlaceholderData: boolean };

/**
 * Liga a ordem pedida à consulta que a traz (§ 6.5 da spec). A consulta usa
 * `sort.order` na chave e `placeholderData: keepPreviousData`, para a lista
 * anterior ficar na tela enquanto a nova chega. Quando a lista da ordem pedida
 * chega, a ordem é lembrada e anunciada; se falha, o controle volta à ordem
 * que está na tela (a consulta volta à chave anterior, que está no cache) e o
 * "Ordenar por" oferece "Tentar de novo". Nada é gravado sem a lista nova.
 */
export function useServerSort<T>(sort: SortControl<T>, query: ServerSortQuery): void {
  const arrived = query.isSuccess && !query.isPlaceholderData;
  // A cada render: só age com uma ordem pendente, e a chegada (ou a falha) a resolve de uma vez.
  useEffect(() => {
    if (!sort.pending) return;
    if (query.isError) sort.fail();
    else if (arrived) sort.settle();
  });
}

/**
 * Ordem por unidade de código UTF-16, a mesma do `sort()` sem função. Aqui não
 * cabe o `Intl.Collator` pt-BR: ele iguala "Ação" e "acao", e duas chaves
 * diferentes empatadas deixariam a assinatura depender da ordem de entrada.
 */
function byCodeUnit(a: string, b: string): number {
  if (a === b) return 0;
  return a < b ? -1 : 1;
}

/** A assinatura do conjunto de chaves (sem ordem): muda quando entra ou sai uma linha. */
function keySetOf(keys: readonly string[]): string {
  return [...keys].sort(byCodeUnit).join("\u0001");
}

type Kept = { order: string; keySet: string; waiting: readonly string[]; keys: readonly string[] };

export type StableOrderOptions<T> = {
  /**
   * O valor do campo `by` desta linha ainda está a caminho (a consulta do
   * prazo, as referências do dia). Só a linha assim marcada, e ainda sem o
   * valor, faz a ordem se refazer quando ele chega. Sem isto, nenhuma espera:
   * o teto que a pessoa acabou de dar a quem não tinha não move a linha.
   */
  isLoading?: (row: T, by: string) => boolean;
  /**
   * Como pôr as linhas na ordem (padrão: `sortRows`, a lista inteira de uma
   * vez). A árvore da Composição passa `sortTree`: a ordem vale entre irmãos
   * e cada filho vem logo depois do pai.
   */
  arrange?: (rows: readonly T[], spec: SortSpec<T>, state: SortState) => T[];
};

/**
 * As linhas na ordem, estável (§ 2.10 da spec). A ordem só é recalculada:
 * - quando a pessoa escolhe uma ordem;
 * - quando entra ou sai uma linha (filtro, ativo novo, troca de carteira);
 * - ao abrir a tela;
 * - quando o valor do campo que ordena chega pela primeira vez a uma linha
 *   que estava carregando (`options.isLoading`).
 *
 * Nos outros casos (preço ao vivo, variação do dia, edição na linha, inclusive
 * a que dá valor a quem não tinha) a ordem das chaves fica e só o conteúdo de
 * cada linha muda: linha que foge do ponteiro durante o pregão é erro de
 * clique garantido. `rows` chega na ordem padrão (é ela que desempata).
 */
export function useStableOrder<T>(
  rows: readonly T[],
  rowKey: (row: T) => string,
  spec: SortSpec<T>,
  state: SortState,
  options: StableOrderOptions<T> = {},
): T[] {
  const effective = effectiveOrder(spec, state);
  const order = effective ? `${effective.by}:${effective.dir}` : "";
  const field = effective ? fieldOf(spec, effective.by) : undefined;
  const keys = rows.map(rowKey);
  const keySet = keySetOf(keys);
  const { isLoading } = options;
  const waiting =
    field && effective && isLoading ? rows.filter((row) => isLoading(row, effective.by) && sortValue(field, row) === null).map(rowKey) : [];

  const arrange = options.arrange ?? sortRows;
  const compute = (): Kept => ({ order, keySet, waiting, keys: arrange(rows, spec, state).map(rowKey) });
  const [kept, setKept] = useState<Kept>(compute);

  const nowWaiting = new Set(waiting);
  const present = new Set(keys);
  const arrived = kept.waiting.some((key) => present.has(key) && !nowWaiting.has(key));
  let current = kept;
  if (kept.order !== order || kept.keySet !== keySet || arrived) {
    current = compute();
    // O padrão "guardar do render anterior" do React: refaz o render antes de pintar.
    setKept(current);
  }

  const byKey = new Map(rows.map((row) => [rowKey(row), row]));
  return current.keys.flatMap((key) => {
    const row = byKey.get(key);
    return row === undefined ? [] : [row];
  });
}
