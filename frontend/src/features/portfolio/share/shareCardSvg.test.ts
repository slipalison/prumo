import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";
import { ASSET_CLASSES } from "../../../api/types";
import { createMoney } from "../../../lib/money";
import { samplePerformance } from "../../../test/performanceHandlers";
import { defaultAssets, defaultChecklists, defaultGoals, toPortfolio } from "../../../test/fixtures";
import { buildShareCard, DEFAULT_SHARE_OPTIONS, type ShareOptions } from "./shareCard";
import {
  CARD_CLASS_COLORS,
  CARD_PALETTE,
  CARD_WIDTH,
  classScale,
  escapeXml,
  renderShareCardSvg,
  svgDataUrl,
  wrapText,
} from "./shareCardSvg";

function card(options: Partial<ShareOptions> = {}, performance = samplePerformance()) {
  return buildShareCard({
    portfolio: toPortfolio(defaultAssets(), defaultGoals(), defaultChecklists()),
    performance,
    options: { ...DEFAULT_SHARE_OPTIONS, ...options },
    money: createMoney(false),
    now: new Date("2026-11-30T15:00:00Z"),
  });
}

/**
 * Lê o SVG como XML. O parser do happy-dom não entende `<![CDATA[`, então o
 * `<style>` sai antes (o navegador de verdade lê o cartão inteiro: conferido na
 * captura da demonstração).
 */
function parse(svg: string): Document {
  return new DOMParser().parseFromString(svg.replace(/<style>[\s\S]*<\/style>/, ""), "image/svg+xml");
}

const render = (options: Partial<ShareOptions> = {}, fonts = "") => renderShareCardSvg(card(options), fonts);

describe("renderShareCardSvg: o desenho do cartão", () => {
  it("é um SVG de 1.080 de largura, bem formado, com a altura que o conteúdo pede", () => {
    const { svg, width, height } = render();
    expect(width).toBe(CARD_WIDTH);
    const doc = parse(svg);
    expect(doc.querySelector("parsererror")).toBeNull();
    const root = doc.documentElement;
    expect(root.getAttribute("width")).toBe("1080");
    expect(root.getAttribute("height")).toBe(String(height));
    expect(root.getAttribute("viewBox")).toBe(`0 0 1080 ${height}`);
    expect(height).toBeGreaterThan(1200);
  });

  it("diz o que o cartão conta: a data, os dois títulos-conclusão, as classes, o CDI e a ressalva", () => {
    const { svg } = render();
    const text = [...parse(svg).querySelectorAll("text")].map((t) => t.textContent);
    const all = text.join(" ");
    expect(all).toContain("Posição em 25/11/2026");
    expect(all).toContain("COMPOSIÇÃO E META POR CLASSE");
    expect(all).toContain("RENTABILIDADE × CDI, 12 MESES");
    for (const part of ["Renda Fixa", "70,8%", "Meta 35,0%", "35,8 p.p. acima", "Carteira", "CDI", "+1,23%", "+0,10%"]) {
      expect(all, part).toContain(part);
    }
    expect(all).toContain("não recomenda compra nem venda");
  });

  it("sem série de rentabilidade, o cartão é só a composição", () => {
    const { svg } = renderShareCardSvg(card({}, samplePerformance({ rebuilding_since: "2026-11-20" })), "");
    expect(svg).not.toContain("RENTABILIDADE");
  });

  it("não depende de nada de fora: sem foreignObject, imagem ou endereço, com o fundo branco próprio", () => {
    const { svg } = render({ showAssets: true, showValues: true });
    expect(svg).not.toMatch(/foreignObject|<image|<script|href=|url\(http|@import/);
    expect(svg).toContain(`fill="${CARD_PALETTE.paper}"`);
    // As cores são literais do tema claro, nunca variável CSS (o cartão não herda a tela).
    expect(svg).not.toContain("var(--");
  });

  it("embute as fontes recebidas e o resto do desenho usa só as famílias do Prumo", () => {
    const css = '@font-face{font-family:"Inter Variable";src:url(data:font/woff2;base64,AAAA)}';
    const { svg } = render({}, css);
    expect(svg).toContain(css);
    expect(svg).toContain('font-family:"Space Grotesk Variable"');
  });

  it("os ativos aumentam o cartão, de dois em dois por linha, e levam o nome escapado", () => {
    const plain = render();
    const withAssets = render({ showAssets: true });
    expect(withAssets.height).toBeGreaterThan(plain.height);
    expect(withAssets.svg).toContain("KNRI11");
  });

  it("texto da pessoa vira texto, nunca marcação: o título próprio é escapado", () => {
    const { svg } = render({ title: 'A & B <img src="x"> "c"' });
    expect(svg).toContain("A &amp; B &lt;img src=&quot;x&quot;&gt; &quot;c&quot;");
    expect(svg).not.toContain("<img");
    expect(parse(svg).querySelector("parsererror")).toBeNull();
  });

  it("o título próprio e o patrimônio, quando existem, empurram o conteúdo para baixo", () => {
    const base = render().height;
    expect(render({ title: "Longo prazo" }).height).toBeGreaterThan(base);
    expect(render({ showValues: true }).height).toBeGreaterThan(base);
  });

  it("sem R$ ligado, nenhum R$ no desenho (nem escondido em atributo)", () => {
    expect(render({ showAssets: true }).svg).not.toContain("R$");
  });

  it("carteira no negativo: a barra vai para a esquerda do zero, que ganha a linha de base", () => {
    const negative = renderShareCardSvg(card({}, samplePerformance({ return_percent: -2.5 })), "");
    expect(negative.svg).toContain('fill-opacity="0.4"');
    expect(render().svg).not.toContain('fill-opacity="0.4"');
  });
});

describe("a escala das barras de classe", () => {
  it("sobe até a dezena seguinte do maior valor (fatia ou meta) e fica entre 10 e 100", () => {
    const row = (current: number, target: number, hasTarget = true) => ({ current, target, hasTarget }) as Parameters<typeof classScale>[0][number];
    expect(classScale([row(70.8, 35)])).toBe(80);
    expect(classScale([row(60, 35)])).toBe(70);
    expect(classScale([row(12, 55)])).toBe(60);
    expect(classScale([row(3, 0, false)])).toBe(10);
    expect(classScale([row(100, 0)])).toBe(100);
    expect(classScale([])).toBe(10);
  });
});

describe("texto no desenho", () => {
  it("quebra entre palavras no orçamento de caracteres e nunca perde uma palavra", () => {
    const text = "Renda Fixa está 35,8 p.p. acima da meta; Ações Internacionais, 20,0 p.p. abaixo";
    const lines = wrapText(text, 34);
    expect(lines.every((l) => l.length <= 34)).toBe(true);
    expect(lines.join(" ").replaceAll(" ", " ")).toBe(text);
    // O número não fica numa linha e a unidade na seguinte.
    expect(lines.some((l) => l.endsWith("20,0") || l.startsWith("p.p."))).toBe(false);
    expect(wrapText("palavra-sem-espaço-muito-comprida-mesmo", 10)).toEqual(["palavra-sem-espaço-muito-comprida-mesmo"]);
    expect(wrapText("", 10)).toEqual([]);
  });

  it("escapa as cinco marcas do XML", () => {
    expect(escapeXml(`<a href="x">&'</a>`)).toBe("&lt;a href=&quot;x&quot;&gt;&amp;'&lt;/a&gt;");
  });

  it("o SVG vira um endereço de imagem que se decodifica de volta", () => {
    const url = svgDataUrl("<svg>ç</svg>");
    expect(url.startsWith("data:image/svg+xml;charset=utf-8,")).toBe(true);
    expect(decodeURIComponent(url.split(",")[1] ?? "")).toBe("<svg>ç</svg>");
  });
});

describe("a paleta do cartão é o tema claro do Prumo", () => {
  // Lê o CSS de verdade (o vitest roda com `css: false`).
  const tokens = readFileSync(resolve(__dirname, "../../../styles/tokens.css"), "utf8");
  const start = tokens.indexOf('[data-theme="light"] {');
  const light = tokens.slice(start, tokens.indexOf("}", start));
  const token = (name: string) => new RegExp(`${name}:\\s*(#[0-9a-f]{6});`, "i").exec(light)?.[1]?.toLowerCase();

  it.each([
    ["ink", "--text"],
    ["muted", "--text-muted"],
    ["subtle", "--text-subtle"],
    ["portfolio", "--series-portfolio"],
    ["cdi", "--series-cdi"],
  ] as const)("%s é o %s do tema claro", (key, name) => {
    expect(CARD_PALETTE[key]).toBe(token(name));
  });

  it.each(ASSET_CLASSES)("a cor de %s é a do tema claro", (assetClass) => {
    expect(CARD_CLASS_COLORS[assetClass]).toBe(token(`--c-${assetClass}`));
  });
});

/** Luminância relativa (WCAG) de `#rrggbb`. */
function luminance(hex: string): number {
  const [r, g, b] = [1, 3, 5].map((i) => {
    const c = parseInt(hex.slice(i, i + 2), 16) / 255;
    return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * (r ?? 0) + 0.7152 * (g ?? 0) + 0.0722 * (b ?? 0);
}

describe("contraste sobre o papel branco", () => {
  const ratio = (hex: string) => 1.05 / (luminance(hex) + 0.05);

  it("o texto passa de 4,5:1", () => {
    for (const color of [CARD_PALETTE.ink, CARD_PALETTE.muted, CARD_PALETTE.subtle]) {
      expect(ratio(color), color).toBeGreaterThanOrEqual(4.5);
    }
  });

  it("as barras (série e classe) passam de 3:1", () => {
    for (const color of [CARD_PALETTE.portfolio, CARD_PALETTE.cdi, ...Object.values(CARD_CLASS_COLORS)]) {
      expect(ratio(color), color).toBeGreaterThanOrEqual(3);
    }
  });
});
