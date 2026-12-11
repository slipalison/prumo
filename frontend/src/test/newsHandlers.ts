import { http, HttpResponse } from "msw";
import type { MagicNumberInputs, News, NewsItem } from "../api/newsTypes";
import { readSortQuery, sortedBy, unknownField, validationProblem, type SortKeys } from "./sortQuery";

/*
 * O servidor falso das notícias e do número mágico do FII. Manchetes e valores
 * FICTÍCIOS (os veículos e os textos não existem), no formato do servidor.
 */

const HOUR_MS = 3_600_000;

const item = (hoursAgo: number, title: string, outlet: string, symbols: string[], slug: string): NewsItem => ({
  published_at: new Date(Date.now() - hoursAgo * HOUR_MS).toISOString(),
  title,
  outlet,
  url: `https://noticias.example/materia/${slug}`,
  symbols,
});

/** As manchetes da carteira de exemplo, da mais nova para a mais velha. */
export function sampleNewsItems(): NewsItem[] {
  return [
    item(2, "KNRI11 anuncia o rendimento de dezembro", "Veículo Alfa", ["KNRI11"], "knri-rendimento"),
    item(5, "Itaúsa (ITSA4) divulga resultado do trimestre", "Veículo Beta", ["ITSA4"], "itsa-resultado"),
    item(9, "Maxi Renda divulga relatório gerencial de outubro", "Veículo Alfa", ["MXRF11"], "mxrf-relatorio"),
    item(30, "HGLG11 e KNRI11 pagam rendimento no mesmo dia", "Veículo Gama", ["HGLG11", "KNRI11"], "hglg-knri"),
    item(52, "KNRI11 compra imóvel logístico", "Veículo Beta", ["KNRI11"], "knri-compra"),
  ];
}

/** As chaves de `GET /news` e a primeira direção de cada uma. */
const NEWS_SORT_KEYS: SortKeys = { published_at: "desc", title: "asc", outlet: "asc" };

/** Os campos de `NewsQuery` (o servidor recusa outro: `deny_unknown_fields`). */
const NEWS_FIELDS = ["symbol", "days", "limit", "sort", "direction"];

/** O que o servidor manda para estas manchetes: a contagem da janela inteira, e só então o corte. */
export function newsResponse(all: readonly NewsItem[], symbol: string | null, url?: URL, limit = 100): News {
  const items = all.filter((n) => symbol === null || n.symbols.includes(symbol));
  const counts = new Map<string, number>();
  for (const item of items) for (const s of item.symbols) counts.set(s, (counts.get(s) ?? 0) + 1);
  // Sem `sort` e no empate: da mais nova para a mais velha.
  const newest = [...items].sort((a, b) => b.published_at.localeCompare(a.published_at));
  const order = url ? readSortQuery(url.searchParams, NEWS_SORT_KEYS) : null;
  const valueOf = (item: NewsItem, sort: string) => (sort === "title" ? item.title : sort === "outlet" ? item.outlet : item.published_at);
  // Veículo sem nome fica no fim, nos dois sentidos.
  const ordered = order === null || "error" in order ? newest : sortedBy(newest, order.direction, (item) => valueOf(item, order.sort));
  return {
    days: 30,
    updated: new Date(Date.now() - 3 * HOUR_MS).toISOString(),
    items: ordered.slice(0, limit),
    total: items.length,
    by_symbol: [...counts].map(([key, count]) => ({ symbol: key, count })),
  };
}

/**
 * O `GET /news` do servidor (docs/api.md): recusa parâmetro desconhecido,
 * valida a ordem (como `domain::sorting`, com a mensagem dele), filtra pelo
 * ticker, conta a janela, ordena (`published_at`, `title`, `outlet`; veículo
 * sem nome no fim) e corta nas 100.
 */
export function newsHandler(all: () => readonly NewsItem[] = sampleNewsItems) {
  return http.get("/api/v1/news", ({ request }) => {
    const url = new URL(request.url);
    const unknown = unknownField(url.searchParams, NEWS_FIELDS);
    if (unknown !== null) return validationProblem(unknown);
    const order = readSortQuery(url.searchParams, NEWS_SORT_KEYS);
    if (order !== null && "error" in order) return validationProblem(order.error);
    return HttpResponse.json(newsResponse(all(), url.searchParams.get("symbol"), url));
  });
}

const MAGIC: Record<string, Omit<MagicNumberInputs, "symbol">> = {
  KNRI11: { price: 142, price_at: "2026-11-25T17:00:00Z", last_yield: 0.95, last_yield_ex_date: "2026-11-28", owned: 10 },
  // 140,8 ÷ 1,1 = 128 exatos.
  HGLG11: { price: 140.8, price_at: "2026-11-25T17:00:00Z", last_yield: 1.1, last_yield_ex_date: "2026-11-28", owned: 12 },
  MXRF11: { price: 8.37, price_at: "2026-11-25T17:00:00Z", last_yield: 0.09, last_yield_ex_date: "2026-11-28", owned: 100 },
};

export const newsHandlers = [
  newsHandler(),
  http.get("/api/v1/fii/magic-number", ({ request }) => {
    const symbol = new URL(request.url).searchParams.get("symbol") ?? "";
    const known = MAGIC[symbol];
    const body: MagicNumberInputs = known
      ? { symbol, ...known }
      : { symbol, price: null, price_at: null, last_yield: null, last_yield_ex_date: null, owned: null };
    return HttpResponse.json(body);
  }),
];
