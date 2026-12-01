/**
 * O pedido de foco na busca de "Tudo" (`#/tudo`): quem chega pelo atalho de
 * teclado quer digitar, quem chega tocando em "Tudo" quer ler o mapa. O atalho
 * deixa o pedido; a tela o consome ao abrir.
 */
let requested = false;

export function requestSearchFocus(): void {
  requested = true;
}

/** `true` uma vez, se o atalho pediu o foco desde a última leitura. */
export function consumeSearchFocus(): boolean {
  const was = requested;
  requested = false;
  return was;
}

/** O atributo que marca o campo de busca de "Tudo" (o atalho o acha por ele quando a tela já está aberta). */
export const SEARCH_FIELD_ATTRIBUTE = "data-nav-search";
