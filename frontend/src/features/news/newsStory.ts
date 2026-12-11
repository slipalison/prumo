import type { NewsItem, NewsSymbolCount } from "../../api/newsTypes";
import { plural } from "../../lib/format";

/** Quantas manchetes citam cada ticker. */
export function countBySymbol(items: readonly NewsItem[]): Map<string, number> {
  const counts = new Map<string, number>();
  for (const item of items) {
    for (const symbol of item.symbols) counts.set(symbol, (counts.get(symbol) ?? 0) + 1);
  }
  return counts;
}

const NEWS: [string, string] = ["notícia", "notícias"];

/**
 * O título do painel de notícias: a conclusão em uma frase, pela janela
 * inteira (`total` e a contagem por ticker vêm do servidor, antes do corte:
 * trocar a ordem não muda a conclusão). Com mais de um ativo, diz qual aparece
 * mais (um destaque neutro, sem juízo); empate não destaca ninguém.
 */
export function newsHeadline(total: number, bySymbol: readonly NewsSymbolCount[], days: number, symbol: string | null): string {
  const window = `nos últimos ${days} dias`;
  if (total === 0) {
    return symbol ? `Nenhuma notícia de ${symbol} ${window}` : `Nenhuma notícia dos seus ativos ${window}`;
  }
  const count = `${total} ${plural(total, NEWS)}`;
  if (symbol) return `${count} de ${symbol} ${window}`;
  const ranked = [...bySymbol].sort((a, b) => b.count - a.count || a.symbol.localeCompare(b.symbol));
  const [top, second] = ranked;
  if (!top || ranked.length < 2 || second?.count === top.count) return `${count} dos seus ativos ${window}`;
  return `${count} dos seus ativos ${window}; ${top.symbol} aparece mais (${top.count})`;
}

/** O mesmo título, contado sobre as manchetes que vieram (a folha do ativo, que não corta). */
export function newsAnswer(items: readonly NewsItem[], days: number, symbol: string | null): string {
  const bySymbol = [...countBySymbol(items)].map(([key, count]) => ({ symbol: key, count }));
  return newsHeadline(items.length, bySymbol, days, symbol);
}
