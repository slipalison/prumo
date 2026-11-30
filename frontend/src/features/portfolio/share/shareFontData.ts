// Carregado só quando a folha de compartilhar abre (`shareFonts.ts`): as duas
// fontes do Prumo (o subconjunto latino, que cobre o português) como `data:`,
// para irem dentro do SVG. Um SVG usado como imagem não busca nada de fora.
import inter from "@fontsource-variable/inter/files/inter-latin-wght-normal.woff2?inline";
import spaceGrotesk from "@fontsource-variable/space-grotesk/files/space-grotesk-latin-wght-normal.woff2?inline";

/** Os `@font-face` das duas famílias, com o mesmo nome que a tela usa. */
export const CARD_FONT_CSS = [
  `@font-face{font-family:"Inter Variable";font-style:normal;font-weight:100 900;src:url(${inter}) format("woff2")}`,
  `@font-face{font-family:"Space Grotesk Variable";font-style:normal;font-weight:300 700;src:url(${spaceGrotesk}) format("woff2")}`,
].join("\n");
