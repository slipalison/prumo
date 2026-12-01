import { fold } from "../../lib/glossary";
import { searchStems } from "./featureMap";

/** O texto sem acento e sem caixa, com a posição de cada letra dele no texto de origem. */
function foldWithMap(text: string): { folded: string; start: number[]; end: number[] } {
  const start: number[] = [];
  const end: number[] = [];
  let folded = "";
  let offset = 0;
  for (const char of text) {
    const next = offset + char.length;
    const plain = fold(char);
    for (let k = 0; k < plain.length; k += 1) {
      start.push(offset);
      end.push(next);
    }
    folded += plain;
    offset = next;
  }
  return { folded, start, end };
}

/**
 * Os trechos de `text` que a busca achou, como pares [início, fim) no texto de
 * origem: a busca inteira onde ela aparece; se ela é uma frase ("declarar o
 * IR") e não aparece inteira, cada palavra que importa. Sem acento e sem caixa,
 * como a própria busca.
 */
export function matchRanges(text: string, query: string): Array<[number, number]> {
  const needle = fold(query.trim());
  if (needle === "") return [];
  const { folded, start, end } = foldWithMap(text);
  const patterns = folded.includes(needle) ? [needle] : searchStems(needle);
  const found: Array<[number, number]> = [];
  for (const pattern of patterns) {
    for (let from = folded.indexOf(pattern); from !== -1; from = folded.indexOf(pattern, from + pattern.length)) {
      const first = start[from];
      const last = end[from + pattern.length - 1];
      if (first !== undefined && last !== undefined) found.push([first, last]);
    }
  }
  found.sort((a, b) => a[0] - b[0]);
  const merged: Array<[number, number]> = [];
  for (const range of found) {
    const last = merged.at(-1);
    if (last && range[0] <= last[1]) last[1] = Math.max(last[1], range[1]);
    else merged.push([range[0], range[1]]);
  }
  return merged;
}
