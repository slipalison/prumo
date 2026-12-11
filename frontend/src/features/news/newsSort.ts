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

/**
 * O subtítulo pela ordem que está na tela (§ 6.4 da spec). Cortada (a janela
 * tem mais que as que vieram): "As 100 mais novas das 240 manchetes", "As 100
 * primeiras pelo título, de A a Z, das 240"; com o filtro de um ativo, "As 100
 * mais novas manchetes de VALE3". Inteira: "5 manchetes, da mais nova para a
 * mais velha". Sem manchete, nada (o vazio já diz).
 */
export function newsSubtitle(order: SortOrder, shown: number, total: number, symbol: string | null): string | undefined {
  if (shown <= 0) return undefined;
  const asc = order.dir === "asc";
  const of = symbol ? ` de ${symbol}` : "";
  const by = order.by === "title" ? `pelo título, ${AZ(order.dir)}` : `pelo veículo, ${AZ(order.dir)}`;
  const byDate = order.by === "published_at";
  if (total > shown) {
    if (byDate) {
      const age = asc ? "mais velhas" : "mais novas";
      return symbol ? `As ${shown} ${age} manchetes${of}` : `As ${shown} ${age} das ${total} manchetes`;
    }
    return symbol ? `As ${shown} primeiras manchetes${of} ${by}` : `As ${shown} primeiras ${by}, das ${total}`;
  }
  const phrase = byDate ? (asc ? "da mais velha para a mais nova" : "da mais nova para a mais velha") : by;
  return `${shown} ${plural(shown, ["manchete", "manchetes"])}${of}, ${phrase}`;
}
