import { termsIn, type GlossaryEntry } from "./glossary";

/*
 * Uma frase corrida com as siglas marcadas (docs/design.md, "Glossário e
 * Term"): a regra da Análise ("Pelo menos 70% do valor em FIIs vem de fundos
 * com P/VP de até 1,10"), o critério do rastreador. Marca **uma vez por
 * bloco**: quem monta o bloco (uma tabela, um painel) passa o mesmo conjunto
 * `used` para todas as frases dele, e o termo já marcado sai como texto.
 */

export type TermPiece = string | { id: string; text: string };

const WORD = String.raw`\p{L}\p{N}`;
/** Sigla só com a caixa exata (a mesma regra de `lib/glossary.ts`). */
const ACRONYM = /^[A-Z0-9][A-Z0-9&/.]+s?$/;
const escapeRegExp = (text: string) => text.replaceAll(/[.*+?^${}()|[\]\\/]/g, String.raw`\$&`);

/** Onde a primeira grafia do termo aparece na frase (a mais longa, empatadas no começo). */
function firstHit(entry: GlossaryEntry, text: string): { at: number; end: number } | null {
  let best: { at: number; end: number } | null = null;
  for (const spelling of [entry.term, ...(entry.aliases ?? [])]) {
    const pattern = new RegExp(String.raw`(?<![${WORD}])${escapeRegExp(spelling)}(?![${WORD}])`, ACRONYM.test(spelling) ? "u" : "iu");
    const match = pattern.exec(text);
    if (!match) continue;
    const hit = { at: match.index, end: match.index + match[0].length };
    if (!best || hit.at < best.at || (hit.at === best.at && hit.end > best.end)) best = hit;
  }
  return best;
}

/**
 * A frase em pedaços: texto e termos do glossário. Só a primeira grafia de
 * cada termo, e só os termos que ainda não estão em `used` (que a função
 * acrescenta). Palavra comum (`auto: false`) não é marcada.
 */
export function termPieces(text: string, used: Set<string> = new Set()): TermPiece[] {
  const hits = termsIn(text)
    .filter((entry) => !used.has(entry.id))
    .map((entry) => ({ entry, hit: firstHit(entry, text) }))
    .filter((one): one is { entry: GlossaryEntry; hit: { at: number; end: number } } => one.hit !== null)
    .sort((a, b) => a.hit.at - b.hit.at);
  const pieces: TermPiece[] = [];
  let cursor = 0;
  for (const { entry, hit } of hits) {
    if (hit.at < cursor) continue;
    if (hit.at > cursor) pieces.push(text.slice(cursor, hit.at));
    pieces.push({ id: entry.id, text: text.slice(hit.at, hit.end) });
    used.add(entry.id);
    cursor = hit.end;
  }
  if (cursor < text.length) pieces.push(text.slice(cursor));
  return pieces;
}
