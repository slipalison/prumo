import { http, HttpResponse } from "msw";
import type { MagicNumberInputs, News, NewsItem } from "../api/newsTypes";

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

export function newsOf(symbol: string | null): News {
  const items = sampleNewsItems().filter((n) => symbol === null || n.symbols.includes(symbol));
  return { days: 30, updated: new Date(Date.now() - 3 * HOUR_MS).toISOString(), items };
}

const MAGIC: Record<string, Omit<MagicNumberInputs, "symbol">> = {
  KNRI11: { price: 142, price_at: "2026-11-25T17:00:00Z", last_yield: 0.95, last_yield_ex_date: "2026-11-28", owned: 10 },
  // 140,8 ÷ 1,1 = 128 exatos.
  HGLG11: { price: 140.8, price_at: "2026-11-25T17:00:00Z", last_yield: 1.1, last_yield_ex_date: "2026-11-28", owned: 12 },
  MXRF11: { price: 8.37, price_at: "2026-11-25T17:00:00Z", last_yield: 0.09, last_yield_ex_date: "2026-11-28", owned: 100 },
};

export const newsHandlers = [
  http.get("/api/v1/news", ({ request }) => {
    const symbol = new URL(request.url).searchParams.get("symbol");
    return HttpResponse.json(newsOf(symbol));
  }),
  http.get("/api/v1/fii/magic-number", ({ request }) => {
    const symbol = new URL(request.url).searchParams.get("symbol") ?? "";
    const known = MAGIC[symbol];
    const body: MagicNumberInputs = known
      ? { symbol, ...known }
      : { symbol, price: null, price_at: null, last_yield: null, last_yield_ex_date: null, owned: null };
    return HttpResponse.json(body);
  }),
];
