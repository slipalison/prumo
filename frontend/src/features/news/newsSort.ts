import { NEWS_SORT_KEYS, type NewsItem, type NewsOrder } from "../../api/newsTypes";
import { plural } from "../../lib/format";
import { orderParams, type SortOrder, type SortSpec, type SortState } from "../../lib/sort";

/*
 * A ordem de Agenda › Notícias (docs/api.md, `GET /news`): o servidor junta a
 * mesma notícia, ordena e só então corta nas 100. A tela não reordena o que
 * chega; o subtítulo diz o recorte, e o título (a conclusão) não muda com a
 * ordem.
 */

export const NEWS_SORT: SortSpec<NewsItem> = {
  id: "agenda.noticias",
  defaultIs: { by: "published_at", dir: "desc" },
  fields: [
    { key: "published_at", label: "Quando", kind: "date", value: (item) => item.published_at },
    { key: "title", label: "Título", kind: "text", value: (item) => item.title },
    { key: "outlet", label: "Veículo", kind: "text", value: (item) => item.outlet },
  ],
};

/** O `sort` e o `direction` do pedido: sempre os dois, inclusive na ordem padrão. */
export function newsOrder(state: SortState): NewsOrder | null {
  const order = orderParams(NEWS_SORT, state);
  const sort = NEWS_SORT_KEYS.find((key) => key === order?.sort);
  return sort && order ? { sort, direction: order.direction } : null;
}

const AZ = (dir: SortOrder["dir"]) => (dir === "asc" ? "de A a Z" : "de Z a A");

/** " de VALE3" com o filtro de um ativo; sem ele, nada. */
const ofSymbol = (symbol: string | null) => (symbol ? ` de ${symbol}` : "");

/** A ordem por texto: "pelo título, de A a Z" ou "pelo veículo, de Z a A". */
function byText(order: SortOrder): string {
  return order.by === "title" ? `pelo título, ${AZ(order.dir)}` : `pelo veículo, ${AZ(order.dir)}`;
}

/** Cortada: quais entraram. "As 100 mais novas das 240 manchetes", "As 100 primeiras manchetes de VALE3 pelo título, de A a Z". */
function cutSubtitle(order: SortOrder, shown: number, total: number, symbol: string | null): string {
  if (order.by === "published_at") {
    const age = order.dir === "asc" ? "mais velhas" : "mais novas";
    return symbol ? `As ${shown} ${age} manchetes${ofSymbol(symbol)}` : `As ${shown} ${age} das ${total} manchetes`;
  }
  const by = byText(order);
  return symbol ? `As ${shown} primeiras manchetes${ofSymbol(symbol)} ${by}` : `As ${shown} primeiras ${by}, das ${total}`;
}

/** Inteira: em que ordem. "da mais nova para a mais velha", ou a ordem por texto. */
function wholeOrder(order: SortOrder): string {
  if (order.by !== "published_at") return byText(order);
  return order.dir === "asc" ? "da mais velha para a mais nova" : "da mais nova para a mais velha";
}

/**
 * O subtítulo pela ordem que está na tela (§ 6.4 da spec). Cortada (a janela
 * tem mais que as que vieram): "As 100 mais novas das 240 manchetes", "As 100
 * primeiras pelo título, de A a Z, das 240"; com o filtro de um ativo, "As 100
 * mais novas manchetes de VALE3". Inteira: "5 manchetes, da mais nova para a
 * mais velha". Sem manchete, nada (o vazio já diz).
 */
export function newsSubtitle(order: SortOrder, shown: number, total: number, symbol: string | null): string | undefined {
  if (shown <= 0) return undefined;
  if (total > shown) return cutSubtitle(order, shown, total, symbol);
  return `${shown} ${plural(shown, ["manchete", "manchetes"])}${ofSymbol(symbol)}, ${wholeOrder(order)}`;
}
