import type { NewsItem, NewsListKey, NewsSymbolCount } from "../../api/newsTypes";
import { isoDay } from "../../lib/dates";
import { formatRelative, joinNames, plural } from "../../lib/format";
import { dayOfInstant } from "../movement/movementText";

/** O nome de cada lista, com as palavras da pessoa. */
export const NEWS_LIST_LABEL: Record<NewsListKey, string> = {
  holdings: "Minhas posições",
  follows: "Títulos que sigo",
  market: "Mercado em geral",
};

/** A lista no endereço de Agenda › Notícias (`?lista=seguidos`). */
const LIST_ADDRESS: Record<NewsListKey, string> = { holdings: "posicoes", follows: "seguidos", market: "mercado" };

/** O endereço de Agenda › Notícias aberta numa lista. */
export function newsListHref(list: NewsListKey): string {
  return `#/agenda/noticias?lista=${LIST_ADDRESS[list]}`;
}

/** A lista que o endereço pede; `null` quando ele não pede nenhuma que exista. */
export function newsListOf(query: URLSearchParams): NewsListKey | null {
  const wanted = query.get("lista");
  const keys = Object.keys(LIST_ADDRESS) as NewsListKey[];
  return keys.find((key) => LIST_ADDRESS[key] === wanted) ?? null;
}

/** A chave de uma matéria: a mesma notícia em duas listas tem a mesma. */
export function newsKey(item: NewsItem): string {
  return `${item.url}|${item.published_at}`;
}

/** Só endereço `https` vira link: título e link são texto de fora. */
export function isWebAddress(url: string): boolean {
  return url.startsWith("https://");
}

const DAY_MS = 86_400_000;

/** Depois de quantos dias "há N dias" vira a data. */
const LAST_COUNTED_DAY = 7;

/** Quantos dias de calendário (de Brasília) separam os dois instantes. */
function daysBetween(from: string, to: string): number {
  return Math.round((Date.parse(`${to}T12:00:00Z`) - Date.parse(`${from}T12:00:00Z`)) / DAY_MS);
}

/** Há quanto tempo a matéria saiu: "há 2 h", "ontem", "há 3 dias" e, depois de uma semana, "18/12". */
export function newsAge(iso: string, now: Date = new Date()): string {
  const published = Date.parse(iso);
  if (Number.isNaN(published)) return "";
  if (now.getTime() - published < DAY_MS) return formatRelative(iso, now);
  const day = dayOfInstant(iso);
  const today = dayOfInstant(now.toISOString());
  const days = daysBetween(day, today);
  if (days <= 1) return "ontem";
  if (days <= LAST_COUNTED_DAY) return `há ${days} dias`;
  return isoDay(day, day.slice(0, 4) !== today.slice(0, 4));
}

/** Quantas manchetes citam cada ticker. */
export function countBySymbol(items: readonly NewsItem[]): Map<string, number> {
  const counts = new Map<string, number>();
  for (const item of items) {
    for (const symbol of item.symbols) counts.set(symbol, (counts.get(symbol) ?? 0) + 1);
  }
  return counts;
}

const NEWS: [string, string] = ["notícia", "notícias"];

/** De quem são as notícias de cada lista, no meio da frase. */
const LIST_SUBJECT: Record<NewsListKey, string> = { holdings: "dos seus ativos", follows: "do que você segue", market: "do mercado" };

/** A lista (ou o ativo do filtro) sem nenhuma manchete. */
export function noNewsText(list: NewsListKey, days: number, symbol: string | null = null): string {
  if (symbol) return `Nenhuma notícia de ${symbol} nos últimos ${days} dias`;
  if (list === "market") return "Nenhuma notícia do mercado agora";
  return `Nenhuma notícia ${LIST_SUBJECT[list]} nos últimos ${days} dias`;
}

/** As manchetes de um papel de fora da B3 não existem na fonte: dito com o nome de cada um. */
export function uncoveredText(symbols: readonly string[]): string | null {
  if (symbols.length === 0) return null;
  const names = joinNames(symbols);
  return `Sem fonte de notícia para ${names}: ${plural(symbols.length, ["é um papel", "são papéis"])} de fora da B3.`;
}

/**
 * O título do painel de notícias: a conclusão em uma frase, pela janela
 * inteira (`total` e a contagem por ticker vêm do servidor, antes do corte:
 * trocar a ordem não muda a conclusão). Com mais de um ativo, diz qual aparece
 * mais (um destaque neutro, sem juízo); empate não destaca ninguém.
 */
export function newsHeadline(
  total: number,
  bySymbol: readonly NewsSymbolCount[],
  days: number,
  symbol: string | null,
  list: NewsListKey = "holdings",
): string {
  if (total === 0) return noNewsText(list, days, symbol);
  const window = `nos últimos ${days} dias`;
  const count = `${total} ${plural(total, NEWS)}`;
  if (symbol) return `${count} de ${symbol} ${window}`;
  const subject = LIST_SUBJECT[list];
  const ranked = [...bySymbol].sort((a, b) => b.count - a.count || a.symbol.localeCompare(b.symbol));
  const [top, second] = ranked;
  if (!top || ranked.length < 2 || second?.count === top.count) return `${count} ${subject} ${window}`;
  return `${count} ${subject} ${window}; ${top.symbol} aparece mais (${top.count})`;
}

/** O mesmo título, contado sobre as manchetes que vieram (a folha do ativo, que não corta). */
export function newsAnswer(items: readonly NewsItem[], days: number, symbol: string | null): string {
  const bySymbol = [...countBySymbol(items)].map(([key, count]) => ({ symbol: key, count }));
  return newsHeadline(items.length, bySymbol, days, symbol);
}
