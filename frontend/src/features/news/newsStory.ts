import type { NewsItem } from "../../api/newsTypes";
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
 * O título do painel de notícias: a conclusão em uma frase. Com mais de um
 * ativo, diz qual aparece mais (um destaque neutro, sem juízo); empate não
 * destaca ninguém.
 */
export function newsAnswer(items: readonly NewsItem[], days: number, symbol: string | null): string {
  const window = `nos últimos ${days} dias`;
  if (items.length === 0) {
    return symbol ? `Nenhuma notícia de ${symbol} ${window}` : `Nenhuma notícia dos seus ativos ${window}`;
  }
  const count = `${items.length} ${plural(items.length, NEWS)}`;
  if (symbol) return `${count} de ${symbol} ${window}`;
  const ranked = [...countBySymbol(items)].sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]));
  const [top, second] = ranked;
  if (!top || ranked.length < 2 || (second && second[1] === top[1])) return `${count} dos seus ativos ${window}`;
  return `${count} dos seus ativos ${window}; ${top[0]} aparece mais (${top[1]})`;
}
