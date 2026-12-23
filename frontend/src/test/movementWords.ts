import { offending } from "./bannedWords";

/**
 * O que os movimentos nunca dizem (docs/design.md, "Movimentos"): palavra de
 * juízo, de previsão ou de estatística. "Especulação" e "bolha" existem só nas
 * palavras de busca, que não aparecem na tela.
 */
const NEVER = new RegExp(
  [
    "anormal",
    "atípic[oa]s?",
    "desvio",
    "VWAP",
    "giro",
    "liquidez do dia",
    "explosão",
    "disparada",
    "derretimento",
    "vai voltar",
    "tende a voltar",
    "corrigiu",
    "eufóric[oa]",
    "preço real",
    "exager\\w*",
    "especula\\w*",
    "bolha",
    "artificial",
    "sem motivo",
    "sinal fraco",
  ].join("|"),
  "i",
);

/** Os textos que dizem algo proibido: a lista da casa e a dos movimentos. */
export function offendingMovement(texts: readonly string[]): string[] {
  return [...offending(texts), ...texts.filter((text) => NEVER.test(text))];
}
