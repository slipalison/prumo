/*
 * As fontes do cartão. O PNG nasce de um SVG desenhado num `<canvas>`, e ali a
 * fonte da página não vale: sem elas dentro do SVG o texto sai na fonte do
 * sistema. Por isso o cartão só é rasterizado depois que esta carga termina.
 */

let loading: Promise<string> | null = null;

/** Os `@font-face` com as fontes embutidas; carrega uma vez e lembra. */
export function loadCardFonts(): Promise<string> {
  // Falha não fica guardada: a próxima abertura tenta de novo.
  loading ??= import("./shareFontData")
    .then((module) => module.CARD_FONT_CSS)
    .catch((error: unknown) => {
      loading = null;
      throw error;
    });
  return loading;
}
