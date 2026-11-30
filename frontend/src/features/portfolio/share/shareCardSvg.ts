import type { AssetClass } from "../../../api/types";
import type { ShareAssetRow, ShareBar, ShareCard, ShareClassRow } from "./shareCard";

/*
 * O desenho do cartão: um SVG próprio, em texto, com tudo dentro (cores,
 * fontes, medidas). Ele vai para fora do app, então não herda nada da tela:
 * as cores são as do tema CLARO, copiadas dos tokens (um teste confere que não
 * se separam) e valem seja qual for o tema da pessoa. O mesmo SVG é a prévia,
 * a imagem PNG (rasterizada no navegador) e a folha impressa.
 *
 * Nada de `foreignObject` (o canvas fica "sujo" no Safari) nem de recurso
 * externo (um SVG usado como imagem não carrega nada de fora): as fontes vão
 * embutidas (`shareFonts.ts`). Texto não se mede aqui; as quebras de linha
 * usam um orçamento de caracteres folgado.
 */

/** A paleta do cartão: os tokens do tema claro (`styles/tokens.css`), mais o papel branco. */
export const CARD_PALETTE = {
  /** O fundo do cartão: branco, para ler em qualquer chat, e-mail ou folha. */
  paper: "#ffffff",
  ink: "#0e1326", // --text
  muted: "#3d4662", // --text-muted
  subtle: "#515b78", // --text-subtle
  portfolio: "#b97800", // --series-portfolio
  cdi: "#257de0", // --series-cdi
} as const;

/** A cor de cada classe: os `--c-*` do tema claro. */
export const CARD_CLASS_COLORS: Record<AssetClass, string> = {
  br_stocks: "#047857",
  br_reits: "#a16207",
  intl_stocks: "#0369a1",
  us_reits: "#be185d",
  crypto: "#6d28d9",
  fixed_income: "#c2410c",
  intl_fixed_income: "#5b4bc4",
};

/** A largura do cartão, em unidades do desenho; o PNG sai em 2× disto (`shareRaster.ts`). */
export const CARD_WIDTH = 1080;

const MARGIN = 64;
const CONTENT = CARD_WIDTH - 2 * MARGIN;
const RIGHT = CARD_WIDTH - MARGIN;

/** Quantos caracteres cabem por linha em cada tamanho (a fonte é larga: orçamento folgado). */
const TITLE_CHARS = 40;
const SUBTITLE_CHARS = 66;
const FOOTER_CHARS = 80;

const ROW_HEIGHT = 132;
const ASSET_LINE = 38;
const ASSET_COLUMN = 440;
const ASSET_GAP = 40;

const SANS = '"Inter Variable", Inter, system-ui, -apple-system, "Segoe UI", Roboto, sans-serif';
const DISPLAY = '"Space Grotesk Variable", "Inter Variable", system-ui, sans-serif';

/** Texto de usuário (título próprio, nome de ativo) vira texto de XML. */
export function escapeXml(text: string): string {
  return text.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;").replaceAll('"', "&quot;");
}

/** O número fica colado à unidade que o explica ("20,0 p.p.", "12 meses"): a quebra não os separa. */
const GLUE = /(\d) (?=p\.p\.|meses|anos?(?![a-z]))/g;

/** Quebra o texto em linhas de até `limit` caracteres, entre palavras. */
export function wrapText(text: string, limit: number): string[] {
  const lines: string[] = [];
  let current = "";
  for (const word of text.replaceAll(GLUE, "$1\u00a0").split(/ +/).filter(Boolean)) {
    if (current && `${current} ${word}`.length > limit) {
      lines.push(current);
      current = word;
    } else {
      current = current ? `${current} ${word}` : word;
    }
  }
  if (current) lines.push(current);
  return lines;
}

type TextOptions = {
  size: number;
  fill: string;
  weight?: number;
  anchor?: "start" | "end";
  display?: boolean;
  spacing?: number;
};

/** Um `<text>`: `x`, `y` são o canto da linha de base. */
function text(x: number, y: number, content: string, o: TextOptions): string {
  const attrs = [
    `x="${x}"`,
    `y="${y}"`,
    `font-size="${o.size}"`,
    `font-weight="${o.weight ?? 400}"`,
    `fill="${o.fill}"`,
    o.anchor === "end" ? 'text-anchor="end"' : "",
    o.spacing ? `letter-spacing="${o.spacing}"` : "",
    `class="${o.display ? "d" : "s"}"`,
  ];
  return `<text ${attrs.filter(Boolean).join(" ")}>${escapeXml(content)}</text>`;
}

function rect(x: number, y: number, width: number, height: number, fill: string, extra = ""): string {
  const radius = Math.min(height, width) / 2;
  return `<rect x="${round(x)}" y="${round(y)}" width="${round(width)}" height="${height}" rx="${round(radius)}" fill="${fill}" ${extra}/>`;
}

const round = (value: number) => Math.round(value * 100) / 100;

/** A linha fina que separa as partes: a tinta do texto a 12%. */
function rule(y: number): string {
  return `<rect x="${MARGIN}" y="${y}" width="${CONTENT}" height="2" fill="${CARD_PALETTE.ink}" fill-opacity="0.12"/>`;
}

/** A marca do Prumo (o peso e o fio), no tamanho original de 32 × 40. */
function mark(x: number, y: number): string {
  return `<g transform="translate(${x} ${y})">
<circle cx="16" cy="2.5" r="2" fill="${CARD_PALETTE.ink}"/>
<line x1="16" y1="3" x2="16" y2="16" stroke="${CARD_PALETTE.ink}" stroke-width="1.4"/>
<rect x="9" y="15" width="14" height="4" rx="1.5" fill="#ffe7b0"/>
<path d="M9 19 H23 L16 39 Z" fill="url(#gold)"/>
<path d="M16 19 V39 L23 19 Z" fill="#000" fill-opacity="0.2"/>
</g>`;
}

/** Quem monta o desenho: guarda a posição vertical e junta as peças. */
class Canvas {
  readonly parts: string[] = [];
  y = 56;

  add(part: string): void {
    this.parts.push(part);
  }
}

function header(c: Canvas, card: ShareCard): void {
  c.add(mark(MARGIN, c.y));
  c.add(text(MARGIN + 48, c.y + 31, "Prumo", { size: 34, weight: 700, fill: CARD_PALETTE.ink, display: true }));
  c.add(text(RIGHT, c.y + 31, card.reference, { size: 28, fill: CARD_PALETTE.subtle, anchor: "end" }));
  c.y += 40 + 28;
  c.add(rule(c.y));
  c.y += 2 + 36;
  if (card.customTitle) {
    c.add(text(MARGIN, c.y + 36, card.customTitle, { size: 42, weight: 700, fill: CARD_PALETTE.ink, display: true }));
    c.y += 36 + 44;
  }
  if (card.patrimony) {
    c.add(text(MARGIN, c.y + 26, "Patrimônio", { size: 28, fill: CARD_PALETTE.subtle }));
    c.add(text(MARGIN, c.y + 26 + 64, card.patrimony, { size: 60, weight: 700, fill: CARD_PALETTE.ink, display: true }));
    c.y += 26 + 64 + 56;
  }
}

/** O rótulo da parte, o título-conclusão e o que o gráfico mede. */
function sectionHead(c: Canvas, kicker: string, title: string, subtitle: string): void {
  c.add(text(MARGIN, c.y + 24, kicker.toUpperCase(), { size: 24, weight: 650, fill: CARD_PALETTE.subtle, spacing: 2 }));
  c.y += 24 + 22;
  for (const line of wrapText(title, TITLE_CHARS)) {
    c.add(text(MARGIN, c.y + 38, line, { size: 46, weight: 700, fill: CARD_PALETTE.ink, display: true }));
    c.y += 58;
  }
  c.y += 6;
  for (const line of wrapText(subtitle, SUBTITLE_CHARS)) {
    c.add(text(MARGIN, c.y + 26, line, { size: 26, fill: CARD_PALETTE.muted }));
    c.y += 36;
  }
  c.y += 28;
}

/**
 * O topo da escala das barras de classe: o maior valor com um respiro de 5%,
 * em dezenas (30, 80, 100); a maior barra não vira "100%" por encostar no fim.
 */
export function classScale(rows: readonly ShareClassRow[]): number {
  const largest = Math.max(0, ...rows.flatMap((r) => (r.hasTarget ? [r.current, r.target] : [r.current])));
  return Math.min(100, Math.max(10, Math.ceil((largest * 1.05) / 10) * 10));
}

function assetLines(c: Canvas, assets: readonly ShareAssetRow[]): void {
  const columns = [MARGIN + 32, MARGIN + 32 + ASSET_COLUMN + ASSET_GAP];
  assets.forEach((asset, index) => {
    const left = columns[index % 2] ?? MARGIN;
    const y = c.y + Math.floor(index / 2) * ASSET_LINE;
    c.add(text(left, y + 26, asset.name, { size: 26, fill: CARD_PALETTE.ink }));
    c.add(text(left + ASSET_COLUMN, y + 26, asset.text, { size: 26, fill: CARD_PALETTE.muted, anchor: "end" }));
  });
  c.y += Math.ceil(assets.length / 2) * ASSET_LINE + 12;
}

function classRow(c: Canvas, row: ShareClassRow, scale: number, withValues: boolean): void {
  const color = CARD_CLASS_COLORS[row.assetClass];
  const top = c.y;
  c.add(`<circle cx="${MARGIN + 10}" cy="${top + 20}" r="10" fill="${color}"/>`);
  c.add(text(MARGIN + 32, top + 30, row.label, { size: 30, weight: 600, fill: CARD_PALETTE.ink }));
  c.add(text(RIGHT, top + 32, row.currentText, { size: 36, weight: 700, fill: CARD_PALETTE.ink, anchor: "end", display: true }));
  if (withValues && row.valueText) {
    c.add(text(RIGHT - 150, top + 30, row.valueText, { size: 28, fill: CARD_PALETTE.muted, anchor: "end" }));
  }
  c.add(rect(MARGIN, top + 48, CONTENT, 16, CARD_PALETTE.ink, 'fill-opacity="0.06"'));
  if (row.current > 0) c.add(rect(MARGIN, top + 48, Math.max(8, (row.current / scale) * CONTENT), 16, color));
  if (row.hasTarget) {
    c.add(rect(MARGIN + (row.target / scale) * CONTENT - 2, top + 42, 4, 28, CARD_PALETTE.ink));
  }
  if (row.targetText) c.add(text(MARGIN, top + 94, row.targetText, { size: 26, fill: CARD_PALETTE.muted }));
  if (row.gapText) c.add(text(RIGHT, top + 94, row.gapText, { size: 26, fill: CARD_PALETTE.muted, anchor: "end" }));
  if (row.assets.length === 0) {
    c.y = top + ROW_HEIGHT;
    return;
  }
  // Os ativos ficam colados à classe deles; o respiro maior vem depois da lista (proximidade).
  c.y = top + 112;
  assetLines(c, row.assets);
  c.y += 24;
}

function classesSection(c: Canvas, card: ShareCard): void {
  const { classes } = card;
  sectionHead(c, "Composição e meta por classe", classes.title, classes.subtitle);
  const scale = classScale(classes.rows);
  for (const row of classes.rows) classRow(c, row, scale, card.showsValues);
}

const BAR_LABEL = 190;
const BAR_VALUE = 190;

function barRow(c: Canvas, bar: ShareBar, zero: number, perUnit: number): void {
  const color = bar.key === "cdi" ? CARD_PALETTE.cdi : CARD_PALETTE.portfolio;
  const area = MARGIN + BAR_LABEL;
  const width = Math.abs(bar.value) * perUnit;
  const left = bar.value < 0 ? zero - width : zero;
  c.add(text(MARGIN, c.y + 36, bar.label, { size: 30, weight: 600, fill: CARD_PALETTE.ink }));
  c.add(rect(Math.max(area, left), c.y + 8, Math.max(6, width), 40, color));
  c.add(text(RIGHT, c.y + 40, bar.text, { size: 36, weight: 700, fill: CARD_PALETTE.ink, anchor: "end", display: true }));
  c.y += 72;
}

function returnsSection(c: Canvas, returns: NonNullable<ShareCard["returns"]>): void {
  c.add(rule(c.y));
  c.y += 2 + 36;
  sectionHead(c, "Rentabilidade × CDI, 12 meses", returns.title, returns.subtitle);
  const values = returns.bars.map((b) => b.value);
  const low = Math.min(0, ...values);
  const high = Math.max(0, ...values);
  const span = Math.max(high - low, 0.0001);
  const area = CONTENT - BAR_LABEL - BAR_VALUE;
  const perUnit = area / span;
  const zero = MARGIN + BAR_LABEL + -low * perUnit;
  const top = c.y;
  for (const bar of returns.bars) barRow(c, bar, zero, perUnit);
  if (low < 0) c.add(`<rect x="${round(zero - 1)}" y="${top}" width="2" height="${c.y - top - 12}" fill="${CARD_PALETTE.ink}" fill-opacity="0.4"/>`);
  c.y += 4;
}

function footer(c: Canvas, card: ShareCard): void {
  c.add(rule(c.y));
  c.y += 2 + 30;
  for (const line of wrapText(card.footer, FOOTER_CHARS)) {
    c.add(text(MARGIN, c.y + 22, line, { size: 24, fill: CARD_PALETTE.subtle }));
    c.y += 32;
  }
  c.y += 40;
}

export type RenderedCard = { svg: string; width: number; height: number };

/**
 * O cartão em SVG. `fontCss` são os `@font-face` com as fontes embutidas
 * (`shareFonts.ts`); sem elas o texto cai na fonte do sistema.
 */
export function renderShareCardSvg(card: ShareCard, fontCss: string): RenderedCard {
  const c = new Canvas();
  header(c, card);
  classesSection(c, card);
  if (card.returns) returnsSection(c, card.returns);
  c.y += 8;
  footer(c, card);
  const height = Math.ceil(c.y);
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="${CARD_WIDTH}" height="${height}" viewBox="0 0 ${CARD_WIDTH} ${height}">
<defs>
<linearGradient id="gold" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#ffe3a3"/><stop offset="0.55" stop-color="#f5b73b"/><stop offset="1" stop-color="#a8661a"/></linearGradient>
<style><![CDATA[${fontCss}
text{font-variant-numeric:tabular-nums}
.s{font-family:${SANS}}
.d{font-family:${DISPLAY}}
]]></style>
</defs>
<rect width="${CARD_WIDTH}" height="${height}" fill="${CARD_PALETTE.paper}"/>
${c.parts.join("\n")}
</svg>`;
  return { svg, width: CARD_WIDTH, height };
}

/** O SVG como endereço de imagem: serve de `src` da prévia, da folha impressa e do rasterizador. */
export function svgDataUrl(svg: string): string {
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}
