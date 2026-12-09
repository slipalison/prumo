/*
 * O Prumo informa, nunca recomenda (proposta § 1.4): a lista de palavras que
 * nenhum texto pode ter. "Não é recomendação" / "não recomendação" (o rótulo
 * de estudo e a nota do Rastreador) e o aviso fixo das referências de preço
 * são as únicas menções permitidas, e saem antes da busca. Usada pelos testes das Estratégias, do Rastreador, da Página do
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

/**
 * As menções permitidas: o rótulo "não é recomendação" e o aviso fixo das
 * referências de preço (Análise e Página do ativo), que nomeia o que a
 * referência não diz justamente para dizer que não diz.
 */
export const ALLOWED = /não (é )?recomendação|não diz se o ativo está barato, caro ou se vale comprar/gi;

export function offending(texts: readonly string[]): string[] {
  return texts.map((t) => t.replace(ALLOWED, "")).filter((t) => BANNED.test(t));
}

/** Todo texto visível e o que só o leitor de tela ouve (aria-label, title). */
export function pageTexts(): string[] {
  const main = document.querySelector("main") ?? document.body;
  const labels = [...main.querySelectorAll("[aria-label],[title]")].flatMap((el) => [el.getAttribute("aria-label") ?? "", el.getAttribute("title") ?? ""]);
  return [main.textContent ?? "", ...labels];
}
