/*
 * O Prumo informa, nunca recomenda (proposta § 1.4): a lista de palavras que
 * nenhum texto pode ter. "Não é recomendação" / "não recomendação" (o rótulo
 * de estudo e a nota do Rastreador) é a única menção permitida, e sai antes
 * da busca. Usada pelos testes das Estratégias, do Rastreador, da Página do
 * ativo e da cesta.
 */
export const BANNED = new RegExp(
  [
    "compre",
    "comprar",
    "venda",
    "segure",
    "recomendad[oa]s?",
    "recomendaç(ão|ões)",
    "recomend\\w*",
    "melhor(es)?",
    "pior(es)?",
    "oportunidades?",
    "vale a pena",
    "deveria",
    "você deve",
    "evite",
    "carteira ideal",
    "preço justo",
    "preço-alvo",
    "garantid[oa]s?",
    "vai render",
    "barat[oa]s?",
    "car[oa]s?",
    "top \\d+",
    "medalha",
  ]
    .map((word) => `\\b${word}\\b`)
    .join("|"),
  "i",
);

export const ALLOWED = /não (é )?recomendação/gi;

export function offending(texts: readonly string[]): string[] {
  return texts.map((t) => t.replace(ALLOWED, "")).filter((t) => BANNED.test(t));
}

/** Todo texto visível e o que só o leitor de tela ouve (aria-label, title). */
export function pageTexts(): string[] {
  const main = document.querySelector("main") ?? document.body;
  const labels = [...main.querySelectorAll("[aria-label],[title]")].flatMap((el) => [el.getAttribute("aria-label") ?? "", el.getAttribute("title") ?? ""]);
  return [main.textContent ?? "", ...labels];
}
