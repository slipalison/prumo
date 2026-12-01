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

/** Um termo escolhido pela tela: o trecho como a frase o escreve e a chave do glossário. */
export type TermMark = { word: string; id: string };

/**
 * A frase em pedaços com os termos **que a tela escolheu** (`marks`), para a
 * palavra comum que `termPieces` não marca sozinha ("teto", "nota",
 * "proventos"): a primeira ocorrência de cada termo, como palavra inteira
 * ("teto" não casa em "tetos" nem em "arquiteto"); a marca em minúsculas não
 * olha a caixa, a que tem maiúscula casa só como está escrita. Duas grafias
 * do mesmo termo ("líquido", "líquidos") marcam uma vez só: a que vier primeiro
 * na frase. Trecho que não aparece fica de fora.
 */
export function markedPieces(text: string, marks: readonly TermMark[]): TermPiece[] {
  const found = marks
    .map((mark) => {
      // Grafia com maiúscula ("Proventos", "DY") só casa como está escrita: é o termo como sujeito da frase ou a sigla.
      const flags = /\p{Lu}/u.test(mark.word) ? "u" : "iu";
      const match = new RegExp(String.raw`(?<![${WORD}])${escapeRegExp(mark.word)}(?![${WORD}])`, flags).exec(text);
      return match ? { id: mark.id, at: match.index, text: match[0] } : null;
    })
    .filter((hit): hit is { id: string; at: number; text: string } => hit !== null)
    .sort((a, b) => a.at - b.at || b.text.length - a.text.length);
  const pieces: TermPiece[] = [];
  const used = new Set<string>();
  let cursor = 0;
  for (const hit of found) {
    if (hit.at < cursor || used.has(hit.id)) continue;
    used.add(hit.id);
    if (hit.at > cursor) pieces.push(text.slice(cursor, hit.at));
    pieces.push({ id: hit.id, text: hit.text });
    cursor = hit.at + hit.text.length;
  }
  if (cursor < text.length) pieces.push(text.slice(cursor));
  return pieces;
}

/** As chaves dos termos que os pedaços marcaram (para o próximo texto do bloco não marcar de novo). */
export function markedIds(pieces: readonly TermPiece[]): string[] {
  return pieces.flatMap((piece) => (typeof piece === "string" ? [] : [piece.id]));
}
