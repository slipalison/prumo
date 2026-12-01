/** Um termo do glossário a marcar num texto corrido: a palavra como a frase a escreve e a chave dela. */
export type TermMark = { word: string; id: string };

/** Um pedaço do texto: corrido, ou o termo marcado. */
export type TermPiece = string | { text: string; id: string };

const escape = (value: string) => value.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

/**
 * Parte uma frase pronta (o subtítulo de um painel, o aviso do plano) para a
 * primeira ocorrência de cada termo virar `Term`, como palavra inteira e sem
 * caixa ("teto" não casa em "tetos" nem em "arquiteto"). Termo que não está na
 * frase fica de fora. É o "uma vez por bloco" (docs/design.md, "Glossário"):
 * quem monta o bloco passa só os termos que ainda não marcou.
 */
export function splitTerms(text: string, marks: readonly TermMark[]): TermPiece[] {
  const found = marks
    .map((mark) => {
      const match = new RegExp(`(?<!\\p{L})${escape(mark.word)}(?!\\p{L})`, "iu").exec(text);
      return match ? { ...mark, at: match.index, text: match[0] } : null;
    })
    .filter((hit): hit is TermMark & { at: number; text: string } => hit !== null)
    .sort((a, b) => a.at - b.at);
  const pieces: TermPiece[] = [];
  let cursor = 0;
  for (const hit of found) {
    if (hit.at < cursor) continue;
    if (hit.at > cursor) pieces.push(text.slice(cursor, hit.at));
    pieces.push({ text: hit.text, id: hit.id });
    cursor = hit.at + hit.text.length;
  }
  if (cursor < text.length) pieces.push(text.slice(cursor));
  return pieces;
}

/** As chaves dos termos que os pedaços marcaram (para o próximo texto do bloco não marcar de novo). */
export function markedIds(pieces: readonly TermPiece[]): string[] {
  return pieces.flatMap((piece) => (typeof piece === "string" ? [] : [piece.id]));
}
