import type { ReactNode } from "react";
import { Term } from "../../components/Term";

/** Um termo a marcar num texto: o trecho como a frase o escreve e a chave do glossário. */
export type TermMark = readonly [phrase: string, id: string];

/**
 * Uma frase que já vem pronta de uma função testada (o subtítulo, a resposta do
 * topo) com a **primeira** ocorrência de cada termo marcada por `Term`
 * (docs/design.md, "Glossário": uma vez por bloco, onde o termo é apresentado).
 * O texto não muda: só ganha o pontilhado e a explicação no lugar. Trecho que não
 * aparece na frase fica de fora, e cada termo é marcado uma vez só.
 */
export function withTerms(text: string, marks: readonly TermMark[]): ReactNode {
  const found = marks
    .map(([phrase, id]) => ({ phrase, id, at: text.indexOf(phrase) }))
    .filter((mark) => mark.at >= 0)
    .sort((a, b) => a.at - b.at);
  const parts: ReactNode[] = [];
  const used = new Set<string>();
  let cursor = 0;
  for (const mark of found) {
    if (mark.at < cursor || used.has(mark.id)) continue;
    used.add(mark.id);
    if (mark.at > cursor) parts.push(text.slice(cursor, mark.at));
    parts.push(
      <Term key={`${mark.id}-${mark.at}`} id={mark.id}>
        {mark.phrase}
      </Term>,
    );
    cursor = mark.at + mark.phrase.length;
  }
  if (parts.length === 0) return text;
  if (cursor < text.length) parts.push(text.slice(cursor));
  return <>{parts}</>;
}

/** Os termos da renda que os subtítulos apresentam: o conjunto, o líquido e o bruto, a data com e o imposto retido. */
export const INCOME_TERMS: readonly TermMark[] = [
  ["Proventos", "proventos"],
  ["líquidos", "liquido-bruto"],
  ["brutos", "liquido-bruto"],
  ["líquido", "liquido-bruto"],
  ["data com", "data-com"],
  ["IR retido", "irrf"],
];
