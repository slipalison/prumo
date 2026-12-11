import type { IncomeEvent, IncomeKind, IncomeSortKey } from "../../api/incomeTypes";
import { INCOME_SORT_KEYS } from "../../api/incomeTypes";
import { plural } from "../../lib/format";
import { orderParams, type SortField, type SortOrder, type SortSpec, type SortState } from "../../lib/sort";

/*
 * A ordem das duas listas de proventos que o servidor corta (docs/api.md,
 * `GET /income`): Próximos pagamentos (os 20 de um recorte) e Proventos
 * lançados (os 30 de um recorte). O servidor ordena antes de cortar; a tela
 * não reordena o que chega, e o subtítulo diz o recorte.
 */

/** Quantos pagamentos a receber a lista pede (e o "A receber" do topo conta até aqui). */
export const UPCOMING_LIMIT = 20;

/** Quantos proventos lançados a lista pede. */
export const LEDGER_LIMIT = 30;

/**
 * A ordem do tipo no servidor: a ordem A–Z dos nomes (Amortização, Dividendo,
 * JCP, Juros (cupom), Outro, Rendimento). Um teste confere que segue os nomes.
 */
export const INCOME_KIND_RANK: readonly IncomeKind[] = ["amortization", "dividend", "jcp", "interest", "other", "reit_income"];

const payerOf = (event: IncomeEvent) => event.symbol ?? event.display_name;

const NAME: SortField<IncomeEvent> = { key: "name", label: "Ativo", kind: "text", value: payerOf };

const KIND: SortField<IncomeEvent> = {
  key: "kind",
  label: "Tipo",
  kind: "ordinal",
  value: (event) => event.kind,
  rank: INCOME_KIND_RANK,
  phrases: ["Pelo tipo, de A a Z", "Pelo tipo, de Z a A"],
};

const VALUE: SortField<IncomeEvent> = { key: "value", label: "Valor", kind: "number", value: (event) => event.net };

/** Próximos pagamentos: o mais próximo primeiro. */
export const UPCOMING_SORT: SortSpec<IncomeEvent> = {
  id: "renda.proximos",
  defaultIs: { by: "pay_date", dir: "asc" },
  fields: [{ key: "pay_date", label: "Data", kind: "date", when: "future", value: (event) => event.pay_date }, NAME, KIND, VALUE],
};

/** Proventos lançados: o mais novo primeiro (a lista mistura recebido e a receber). */
export const LEDGER_SORT: SortSpec<IncomeEvent> = {
  id: "renda.lancados",
  defaultIs: { by: "pay_date", dir: "desc" },
  fields: [
    { key: "pay_date", label: "Data", kind: "date", value: (event) => event.pay_date },
    NAME,
    KIND,
    {
      key: "status",
      label: "Situação",
      kind: "status",
      value: (event) => event.status,
      rank: ["upcoming", "received"],
      phrases: ["A receber primeiro", "Recebidos primeiro"],
    },
    VALUE,
  ],
};

/** O `sort` e o `direction` do pedido: sempre os dois, inclusive na ordem padrão (§ 6.5 da spec). */
export function incomeOrder(spec: SortSpec<IncomeEvent>, state: SortState): { sort?: IncomeSortKey; direction?: SortOrder["dir"] } {
  const order = orderParams(spec, state);
  const sort = INCOME_SORT_KEYS.find((key) => key === order?.sort);
  return sort && order ? { sort, direction: order.direction } : {};
}

const AZ = (dir: SortOrder["dir"]) => (dir === "asc" ? "de A a Z" : "de Z a A");

/**
 * O recorte de uma ordem: no teto, `cut` (o nome do filtro entra entre as duas
 * partes: "Os 30 maiores proventos de PETR4"); abaixo dele, a frase depois da
 * contagem ("12 proventos de PETR4, do maior para o menor").
 */
type Parts = { cut: readonly [string, string]; phrase: string };

/** Ativo e tipo: o mesmo texto nas duas listas. */
function textParts(order: SortOrder, limit: number): Parts | null {
  if (order.by !== "name" && order.by !== "kind") return null;
  const by = `${order.by === "name" ? "pelo ativo" : "pelo tipo"}, ${AZ(order.dir)}`;
  return { cut: [`Os ${limit} primeiros`, ` ${by}`], phrase: by };
}

function ledgerParts(order: SortOrder): Parts {
  const text = textParts(order, LEDGER_LIMIT);
  if (text) return text;
  const asc = order.dir === "asc";
  if (order.by === "value") {
    return asc
      ? { cut: [`Os ${LEDGER_LIMIT} menores proventos`, ""], phrase: "do menor para o maior" }
      : { cut: [`Os ${LEDGER_LIMIT} maiores proventos`, ""], phrase: "do maior para o menor" };
  }
  if (order.by === "status") {
    return asc
      ? { cut: [`Os ${LEDGER_LIMIT} primeiros`, ", a receber antes dos recebidos"], phrase: "a receber primeiro" }
      : { cut: [`Os ${LEDGER_LIMIT} primeiros`, ", recebidos antes"], phrase: "recebidos primeiro" };
  }
  return asc
    ? { cut: [`Os ${LEDGER_LIMIT} mais antigos`, ""], phrase: "do mais velho para o mais novo" }
    : { cut: [`Os ${LEDGER_LIMIT} mais recentes`, ""], phrase: "do mais novo para o mais velho" };
}

function upcomingParts(order: SortOrder): Parts {
  const text = textParts(order, UPCOMING_LIMIT);
  if (text) return text;
  const asc = order.dir === "asc";
  if (order.by === "value") {
    return asc
      ? { cut: [`Os ${UPCOMING_LIMIT} menores a receber`, ""], phrase: "do menor para o maior" }
      : { cut: [`Os ${UPCOMING_LIMIT} maiores a receber`, ""], phrase: "do maior para o menor" };
  }
  return asc
    ? { cut: [`Os ${UPCOMING_LIMIT} mais próximos`, ""], phrase: "do mais próximo para o mais distante" }
    : { cut: [`Os ${UPCOMING_LIMIT} mais distantes`, ""], phrase: "do mais distante para o mais próximo" };
}

function subtitle(parts: Parts, limit: number, noun: [string, string], count: number, filter: string | undefined): string | undefined {
  if (count <= 0) return undefined;
  const of = filter ? ` de ${filter}` : "";
  if (count >= limit) return `${parts.cut[0]}${of}${parts.cut[1]}`;
  return `${count} ${plural(count, noun)}${of}, ${parts.phrase}`;
}

/**
 * O subtítulo de Proventos lançados, pela ordem que está na tela: "Os 30 mais
 * recentes", "Os 30 maiores proventos de PETR4", "12 proventos, do maior para
 * o menor". Lista vazia não tem subtítulo (o texto do vazio já diz).
 */
export function ledgerSubtitle(order: SortOrder, count: number, filter?: string): string | undefined {
  return subtitle(ledgerParts(order), LEDGER_LIMIT, ["provento", "proventos"], count, filter);
}

/**
 * O subtítulo de Próximos pagamentos, pela ordem que está na tela: "Os 20 mais
 * próximos", "Os 20 maiores a receber de PETR4", "3 pagamentos, do mais
 * próximo para o mais distante".
 */
export function upcomingSubtitle(order: SortOrder, count: number, filter?: string): string | undefined {
  return subtitle(upcomingParts(order), UPCOMING_LIMIT, ["pagamento", "pagamentos"], count, filter);
}
