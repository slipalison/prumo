import { http, HttpResponse } from "msw";
import { NEWS_LISTS, type MagicNumberInputs, type News, type NewsCoverImage, type NewsItem, type NewsListKey } from "../api/newsTypes";
import { readSortQuery, sortedBy, unknownField, validationProblem, type SortKeys } from "./sortQuery";

/*
 * O servidor falso das notícias e do número mágico do FII. Manchetes e valores
 * FICTÍCIOS (os veículos e os textos não existem), no formato do servidor.
 */

const HOUR_MS = 3_600_000;

/** A capa de uma matéria, no endereço e no tamanho que o servidor manda. */
export function newsCover(id: string): NewsCoverImage {
  const url = `/api/v1/news/covers/${id}`;
  return { url, thumb_url: `${url}?size=thumb`, width: 640, height: 360 };
}

/** Uma manchete FICTÍCIA de `hoursAgo` horas atrás; sem `cover`, a matéria veio sem capa. */
export function newsItem(
  hoursAgo: number,
  title: string,
  outlet: string | null,
  symbols: string[],
  slug: string,
  cover: NewsCoverImage | null = null,
): NewsItem {
  return {
    published_at: new Date(Date.now() - hoursAgo * HOUR_MS).toISOString(),
    title,
    outlet,
    url: `https://noticias.example/materia/${slug}`,
    symbols,
    cover,
  };
}

/** As manchetes da carteira de exemplo, da mais nova para a mais velha. */
export function sampleNewsItems(): NewsItem[] {
  return [
    newsItem(2, "KNRI11 anuncia o rendimento de dezembro", "Veículo Alfa", ["KNRI11"], "knri-rendimento", newsCover("knri-rendimento")),
    newsItem(5, "Itaúsa (ITSA4) divulga resultado do trimestre", "Veículo Beta", ["ITSA4"], "itsa-resultado"),
    newsItem(9, "Maxi Renda divulga relatório gerencial de outubro", "Veículo Alfa", ["MXRF11"], "mxrf-relatorio"),
    newsItem(30, "HGLG11 e KNRI11 pagam rendimento no mesmo dia", "Veículo Gama", ["HGLG11", "KNRI11"], "hglg-knri", newsCover("hglg-knri")),
    newsItem(52, "KNRI11 compra imóvel logístico", "Veículo Beta", ["KNRI11"], "knri-compra"),
  ];
}

/** As manchetes dos seguidos de exemplo (papéis inventados). */
export function sampleFollowNews(): NewsItem[] {
  return [
    newsItem(3, "FORT3 inaugura fábrica e contrata 400 pessoas", "Diário Fictício", ["FORT3"], "fort-fabrica", newsCover("fort-fabrica")),
    newsItem(28, "NOVA3 troca o presidente e mantém o plano de investimento", "Folha Inventada", ["NOVA3"], "nova-presidente"),
  ];
}

/** As manchetes do mercado de exemplo: algumas citam papel, outras não. */
export function sampleMarketNews(): NewsItem[] {
  return [
    newsItem(1, "Bolsa fecha em alta com exportadoras e juros em queda", "Diário Fictício", [], "bolsa-alta", newsCover("bolsa-alta")),
    newsItem(4, "Banco central mantém a taxa e fala em cautela", "Folha Inventada", [], "juros-mantidos"),
    newsItem(6, "GAMA11 lidera as altas entre os fundos imobiliários", "Veículo Beta", ["GAMA11"], "gama-lidera"),
  ];
}

/** O que cada lista tem no banco falso. */
type NewsLists = Record<NewsListKey, () => readonly NewsItem[]>;

const SAMPLE_LISTS: NewsLists = { holdings: sampleNewsItems, follows: sampleFollowNews, market: sampleMarketNews };

/** As chaves de `GET /news` e a primeira direção de cada uma. */
const NEWS_SORT_KEYS: SortKeys = { published_at: "desc", title: "asc", outlet: "asc" };

/** Os campos de `NewsQuery` (o servidor recusa outro: `deny_unknown_fields`). */
const NEWS_FIELDS = ["symbol", "list", "per_symbol", "days", "limit", "sort", "direction"];

/** No máximo `perSymbol` manchetes por ticker, na ordem em que vêm. */
function capped(items: readonly NewsItem[], perSymbol: number | null): NewsItem[] {
  if (perSymbol === null) return [...items];
  const seen = new Map<string, number>();
  return items.filter((item) => {
    const full = item.symbols.some((s) => (seen.get(s) ?? 0) >= perSymbol);
    if (!full) for (const s of item.symbols) seen.set(s, (seen.get(s) ?? 0) + 1);
    return !full;
  });
}

type NewsCut = { symbol?: string | null; url?: URL; limit?: number; perSymbol?: number | null; uncovered?: string[] };

const sortValue = (item: NewsItem, sort: string): string | null => {
  if (sort === "title") return item.title;
  return sort === "outlet" ? item.outlet : item.published_at;
};

/** O que o servidor manda para estas manchetes: a contagem da janela inteira, e só então o corte. */
export function newsResponse(all: readonly NewsItem[], { symbol = null, url, limit = 100, perSymbol = null, uncovered = [] }: NewsCut = {}): News {
  const items = all.filter((n) => symbol === null || n.symbols.includes(symbol));
  const counts = new Map<string, number>();
  for (const item of items) for (const s of item.symbols) counts.set(s, (counts.get(s) ?? 0) + 1);
  // Sem `sort` e no empate: da mais nova para a mais velha.
  const newest = [...items].sort((a, b) => b.published_at.localeCompare(a.published_at));
  const order = url ? readSortQuery(url.searchParams, NEWS_SORT_KEYS) : null;
  // Veículo sem nome fica no fim, nos dois sentidos.
  const ordered = order === null || "error" in order ? newest : sortedBy(newest, order.direction, (item) => sortValue(item, order.sort));
  return {
    days: 30,
    updated: new Date(Date.now() - 3 * HOUR_MS).toISOString(),
    items: capped(ordered, perSymbol).slice(0, limit),
    total: items.length,
    by_symbol: [...counts].map(([key, count]) => ({ symbol: key, count })),
    uncovered,
  };
}

/** Um número inteiro da consulta; `null` sem ele. */
function whole(params: URLSearchParams, key: string): number | null {
  const text = params.get(key);
  return text === null ? null : Number(text);
}

/** O que o servidor recusa em `GET /news`, com a mensagem dele; `null` quando está certo. */
function newsProblem(params: URLSearchParams): string | null {
  const list = params.get("list");
  if (list !== null && !NEWS_LISTS.some((key) => key === list)) return "list: valor desconhecido";
  if (list !== null && params.has("symbol")) return "list e symbol nao vao juntos";
  const perSymbol = whole(params, "per_symbol");
  return perSymbol !== null && !(perSymbol >= 1 && perSymbol <= 10) ? "per_symbol vai de 1 a 10" : null;
}

/**
 * O `GET /news` do servidor (docs/api.md): recusa parâmetro desconhecido e
 * `list` junto de `symbol`, valida a ordem (como `domain::sorting`, com a
 * mensagem dele), escolhe a lista, filtra pelo ticker, conta a janela, ordena
 * (`published_at`, `title`, `outlet`; veículo sem nome no fim), limita por papel
 * e corta nas 100. No mercado, a contagem por ticker vem vazia.
 */
export function newsHandler(all: () => readonly NewsItem[] = sampleNewsItems, others: Partial<NewsLists> = {}, uncovered: string[] = []) {
  const lists: NewsLists = { ...SAMPLE_LISTS, ...others, holdings: all };
  return http.get("/api/v1/news", ({ request }) => {
    const url = new URL(request.url);
    const params = url.searchParams;
    const unknown = unknownField(params, NEWS_FIELDS);
    if (unknown !== null) return validationProblem(unknown);
    const wrong = newsProblem(params);
    if (wrong !== null) return validationProblem(wrong);
    const order = readSortQuery(params, NEWS_SORT_KEYS);
    if (order !== null && "error" in order) return validationProblem(order.error);
    const list = (params.get("list") ?? "holdings") as NewsListKey;
    const symbol = params.get("symbol");
    const items = symbol === null ? lists[list]() : [...lists.holdings(), ...lists.follows()];
    const body = newsResponse(items, {
      symbol,
      url,
      limit: whole(params, "limit") ?? 100,
      perSymbol: whole(params, "per_symbol"),
      uncovered: list === "market" ? [] : uncovered,
    });
    return HttpResponse.json(list === "market" ? { ...body, by_symbol: [] } : body);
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
