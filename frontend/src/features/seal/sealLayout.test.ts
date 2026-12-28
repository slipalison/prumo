import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

/*
 * O que o CSS do selo promete às telas que o recebem (o teste roda sem
 * navegador): nenhuma coluna muda de largura, a linha cresce pouco e nada
 * empurra a página para o lado. O resto se confere na tela.
 */

const read = (path: string) => readFileSync(new URL(path, import.meta.url), "utf8");
const seal = read("./seal.css");
const settings = read("./sealSettings.css");
const market = read("../market/market.css");
const portfolio = read("../../styles/portfolio.css");
const tokens = read("../../styles/tokens.css");
const layout = read("../../styles/layout.css");
const components = read("../../styles/components.css");
const navigation = read("../../styles/navigation.css");

/** O corpo da primeira regra que começa em `selector {`. */
function block(css: string, selector: string): string {
  const start = css.indexOf(`\n${selector} {`);
  expect(start, selector).toBeGreaterThanOrEqual(0);
  return css.slice(start, css.indexOf("}", start));
}

const px = (rem: string | undefined) => Number(rem) * 16;

describe("o selo nas listas não mexe na tabela", () => {
  it("a linha do selo cabe em 18 px, com ou sem o dado", () => {
    const list = block(seal, ".seal-level--list");
    const size = px(/--text-2xs:\s*([\d.]+)rem/.exec(tokens)?.[1]);
    const line = Number(/line-height:\s*([\d.]+)/.exec(list)?.[1]);
    expect(list).toContain("font-size: var(--text-2xs)");
    expect(size * line).toBeLessThanOrEqual(18);
    // O lugar guardado é o da linha de texto: a lista não pula quando o selo chega.
    expect(Number(/min-height:\s*([\d.]+)em/.exec(list)?.[1])).toBe(line);
  });

  /** As colunas da linha da Carteira a partir de cada largura do painel. */
  const rowGrids = portfolio.split("@container (min-width: ").flatMap((part) => {
    const columns = /\.asset-list__cols,\n {2}\.asset-row \{\n {4}grid-template-columns: ([^;]+);/.exec(part)?.[1];
    return columns ? [{ from: Number.parseInt(part, 10), columns }] : [];
  });

  it("Carteira: o selo não pede coluna, e a do nome não encolhe por causa dele", () => {
    expect(rowGrids).toEqual([
      { from: 742, columns: "minmax(132px, 1.2fr) minmax(124px, 1fr) 104px 88px minmax(150px, 1.3fr) 40px" },
      { from: 850, columns: "minmax(140px, 1.2fr) minmax(130px, 1fr) 104px 72px 88px minmax(160px, 1.3fr) 40px" },
    ]);
  });

  it("Carteira: com o link da página, a menor largura das colunas cabe no ponto em que elas aparecem", () => {
    const GAP = 8;
    // O recuo da linha à esquerda, o link e o recuo dele à direita.
    const AROUND = 16 + 44 + 4;
    for (const { from, columns } of rowGrids) {
      // De `minmax(132px, 1.2fr)` conta o mínimo, em px.
      const widths = columns.replaceAll("minmax(", "").split(" ").filter((part) => part.includes("px")).map((part) => Number.parseInt(part, 10));
      const total = widths.reduce((sum, width) => sum + width, 0) + (widths.length - 1) * GAP + AROUND;
      expect(total, `${from}px`).toBeLessThanOrEqual(from);
    }
  });

  it("Rastreador: a coluna do nome tem a largura mínima de antes, e o selo quebra de linha dentro dela", () => {
    expect(/\.market-table--stocks \.market-asset \{\s*min-width: ([^;]+);/.exec(market)?.[1]).toBe("13rem");
    expect(block(seal, ".seal-level")).toContain("min-width: 0");
    expect(block(seal, ".seal-level__text")).toContain("min-width: 0");
    expect(seal).not.toContain("white-space: nowrap;\n  text-overflow");
  });
});

describe("os critérios lado a lado", () => {
  it("nome, estado, número e corpo se alinham; a fonte vai dentro do corpo, e a sobra fica no fim da coluna", () => {
    expect(seal).toContain("grid-template-rows: subgrid;\n    grid-row: span 4;");
  });

  /** As regras de `@container (min-width: …px)`, juntas, na ordem do arquivo. */
  const from = (width: number) => [...seal.matchAll(new RegExp(`@container \\(min-width: ${width}px\\) \\{([\\s\\S]*?)\\n\\}`, "g"))].map((m) => m[1]).join("\n");

  it("a estabilidade é uma linha própria embaixo dos três de dado público, nas mesmas verticais", () => {
    expect(from(720)).toMatch(/\.seal-criteria \{\s*grid-template-columns: repeat\(3, minmax\(0, 1fr\)\);\s*column-gap: var\(--space-6\);/);
    expect(from(720)).toMatch(/\.seal-criterion--segment \{\s*grid-column: 1 \/ -1;\s*grid-template-columns: repeat\(2, minmax\(0, 1fr\)\);/);
    expect(from(1000)).toMatch(/\.seal-criterion--segment \{\s*grid-template-columns: repeat\(3, minmax\(0, 1fr\)\);/);
    // Três colunas a partir de 720 px não ficam mais estreitas do que já eram (218 px).
    expect((720 - 2 * 24) / 3).toBeGreaterThanOrEqual(218);
  });

  it("“Dar a nota de estabilidade” some no mesmo ponto em que os critérios ficam lado a lado", () => {
    expect(from(720)).toMatch(/\.seal-summary__jump \{\s*display: none;/);
    expect(seal).not.toContain("(min-width: 640px)");
  });
});

describe("nada do selo empurra a página para o lado", () => {
  // 360 px de tela, menos a margem da página e a do painel dos dois lados.
  const ROOM = 360 - 2 * 16 - 2 * 16;

  it("nenhuma largura fixa passa do que cabe em 360 px", () => {
    for (const css of [seal, settings]) {
      const fixed = [...css.matchAll(/(?:^|[\s;{])(?:min-)?width:\s*([\d.]+)(px|rem)/g)].map((m) => (m[2] === "rem" ? px(m[1]) : Number(m[1])));
      // Sem os pontos de quebra (`min-width` de `@container`), que não são largura de caixa.
      const boxes = fixed.filter((width) => !css.includes(`(min-width: ${width}px)`));
      expect(Math.max(0, ...boxes)).toBeLessThanOrEqual(ROOM);
    }
  });

  it("o corte da régua perto da ponta esquerda escreve da borda para dentro, não para fora dela", () => {
    // Uma linha que não cabe na caixa alinhada ao fim passa pelo fim, nunca pelo começo.
    const end = block(seal, '.band-scale__tick[data-side="end"]');
    expect(end).toMatch(/left: 0;\s*width: calc\(var\(--at\) - 2px\);\s*text-align: end;\s*translate: none;\s*white-space: nowrap;/);
  });

  it("a coluna do nome de cada nota é da largura da maior palavra", () => {
    expect(seal).toMatch(/\n\.grade-meanings \{\s*grid-template-columns: max-content minmax\(0, 1fr\);/);
    expect(block(seal, ".grade-meanings__item")).toContain("grid-template-columns: subgrid;");
  });

  it("em 320 px, o seletor de visão ocupa a linha do painel e o ⓘ fica com o título", () => {
    const narrow = /@container \(max-width: 19rem\) \{([\s\S]*?)\n\}/.exec(layout)?.[1];
    expect(narrow).toMatch(/\.panel__actions > \.segmented \{\s*flex: 1;/);
    expect(narrow).toMatch(/\.segmented__option \{\s*flex: auto;\s*padding: 0 var\(--space-2\);/);
    // As duas palavras na Inter a 13,6 px e peso 600, o recheio delas e o da cápsula, no painel de uma tela de 320 px.
    expect(56 + 136 + 4 * 8 + 2 * 4).toBeLessThanOrEqual(320 - 2 * 16 - 2 * 16);
    // O título e o ⓘ são um bloco de texto só, que ocupa a linha antes do seletor.
    expect(layout).toMatch(/> :is\(\.panel__title, \.panel__heading\) \{\s*flex: 1 1 min\(16rem, 100%\);/);
  });

  it("a faixa da marca parte de fora, à esquerda: não sobra para a direita em lugar nenhum da régua", () => {
    expect(block(seal, ".band-scale__marker")).toContain("inset: 0 100% auto -100%;");
  });

  it("o aviso da Carteira fica em linha, seja qual for a folha lida por último", () => {
    // `.auto-notice` empilha: sem as duas classes, a ordem das folhas decidia, e o aviso virava um bloco alto.
    expect(block(seal, ".auto-notice.seal-notice")).toContain("flex-flow: row wrap;");
  });

  it("as colunas da linha de nota cabem no ponto em que ela fica lado a lado", () => {
    // Nome e contagens (o que sobrar), pílulas de até 22 rem e um vão de 16 px, a partir de 572 px; o que vale no setor ganha coluna a partir de 960.
    expect(settings).toMatch(/@container \(min-width: 572px\) \{\s*\.grade-row__main \{\s*grid-template-columns: minmax\(0, 1fr\) minmax\(284px, 22rem\);/);
    expect(settings).toMatch(/@container \(min-width: 960px\) \{\s*\.grade-row__main \{\s*grid-template-columns: minmax\(0, 1fr\) minmax\(0, 1fr\) minmax\(284px, 22rem\);/);
    expect(572 - px("22") - 16).toBeGreaterThanOrEqual(200);
    expect((960 - px("22") - 2 * 16) / 2).toBeGreaterThanOrEqual(280);
  });

  it("a linha aberta das tabelas: a conta e as três pílulas lado a lado só quando as duas cabem", () => {
    expect(settings).toMatch(/@container \(min-width: 600px\) \{\s*\.grade-detail__cols \{\s*grid-template-columns: minmax\(0, 1fr\) minmax\(284px, 22rem\);/);
    expect(600 - px("22") - 32).toBeGreaterThanOrEqual(200);
  });
});

describe("a comparação dos segmentos", () => {
  it("a barra e as linhas da bolsa contam as posições da mesma régua", () => {
    // A linha se prende à célula, a barra fica dentro do recuo dela: só dá na mesma posição com o mesmo desconto do valor.
    const table = block(settings, ".segment-compare__table");
    expect(table).toContain("--loss-room: calc(100% - 2 * var(--loss-pad) - var(--loss-label));");
    expect(block(settings, ".loss-bar__fill")).toContain("width: calc(var(--at) * (100% - var(--loss-label)));");
    expect(block(settings, ".loss-bar__line")).toContain("left: calc(var(--loss-pad) + var(--at) * var(--loss-room));");
    expect(block(settings, ".loss-scale__tick")).toContain("left: calc(var(--loss-pad) + var(--at) * var(--loss-room));");
  });

  it("dourado só no segmento com ativo da pessoa, e nenhuma nota com cor", () => {
    expect(block(settings, ".loss-bar__fill")).toContain("background: var(--series-context);");
    expect(block(settings, ".loss-bar__fill.is-own")).toContain("background: var(--series-focus);");
    expect(settings).not.toMatch(/data-grade|--success|--danger|--warning/);
  });
});

describe("onde para o salto de “Dar a nota de estabilidade”", () => {
  it("no celular, abaixo do esmaecido da faixa do alto e acima da navegação; na folha, que não as tem, só um respiro", () => {
    const mobile = /@media \(max-width: 959px\) \{\s*\.page \.grade-guide,\s*\.page \.grade-picker \{([^}]*)\}/.exec(seal)?.[1];
    expect(mobile).toContain("scroll-margin-top: calc(var(--sticky-top-mobile) + var(--space-4) + env(safe-area-inset-top));");
    expect(mobile).toContain("scroll-margin-bottom: calc(96px + env(safe-area-inset-bottom));");
    const token = (name: string) => Number(new RegExp(`--${name}: (\\d+)px`).exec(tokens)?.[1]);
    const fade = Number(/\.nav::before \{[^}]*safe-area-inset-top\) \+ (\d+)px/.exec(navigation)?.[1]);
    expect(token("sticky-top-mobile") + token("space-4")).toBe(fade);
    expect(seal).toMatch(/\.grade-guide,\s*\.grade-picker \{\s*scroll-margin-block: var\(--space-2\);/);
  });
});

describe("as pílulas com o desenho", () => {
  // Medido na Inter a 13,6 px e peso 650, sem o kerning.
  const WORDS = 48.3 + 88.4 + 52.2;
  const ICONS = 3 * (16 + 4);
  const PADDING = 3 * 2 * 4 + 2 * 4 + 2 * 4;

  it("lado a lado, as três cabem até o ponto em que o desenho vai para cima da palavra", () => {
    expect(block(seal, ".grade-picker__pills")).toContain("grid-template-columns: repeat(3, auto);");
    const top = px(/@container \(min-width: [\d.]+rem\) and \(max-width: ([\d.]+)rem\)/.exec(seal)?.[1]);
    expect(WORDS + ICONS + PADDING).toBeLessThanOrEqual(top);
    // A tela de 390 px e a de 375 px, até no segmento recuado dentro do setor, ficam lado a lado; a de 360 px, não.
    const panel = (screen: number) => screen - 2 * 16 - 2 * 16;
    expect(panel(390)).toBeGreaterThan(top);
    expect(panel(375) - 13).toBeGreaterThan(top);
    expect(panel(360)).toBeLessThanOrEqual(top);
  });

  it("o desenho não tem cor própria: é a tinta da palavra", () => {
    expect(block(seal, ".grade-mark")).not.toContain("color");
  });
});

describe("alvos de toque de 44 px", () => {
  const touch = (css: string) => [...css.matchAll(/@media \(pointer: coarse\) \{([\s\S]*?)\n\}/g)].map((m) => m[1]).join("\n");

  it("as pílulas crescem para o alvo do toque", () => {
    expect(touch(seal)).toMatch(/\.grade-picker__pill \{\s*min-height: var\(--touch\);/);
  });

  it.each([
    [seal, ".seal-line__action", 24],
    [seal, ".seal-section__link", 32],
    [seal, ".seal-compare__grade", 24],
  ] as const)("%#: o link baixo ganha a diferença em volta", (css, selector, height) => {
    const inset = new RegExp(`\\${selector}::after \\{\\s*inset: -(\\d+)px`).exec(touch(css));
    expect(inset, selector).not.toBeNull();
    expect(height + 2 * Number(inset?.[1])).toBeGreaterThanOrEqual(44);
  });

  it.each([
    [seal, "grade-back"],
    [seal, "stability__link"],
    [settings, "grade-toggle"],
    [settings, "grade-row__toggle"],
    [components, "segmented__option"],
  ] as const)("%#: o botão sozinho na linha dele cresce para o alvo do toque", (css, name) => {
    expect(touch(css)).toMatch(new RegExp(`\\.${name} \\{\\s*min-height: var\\(--touch\\);`));
  });

  it("“Dar as notas”, no meio da frase do Rastreador, cresce mais para baixo: em cima estão as fichas", () => {
    const [, above, below] = /\.seal-filter__link::after \{\s*inset: -(\d+)px -\d+px -(\d+)px/.exec(touch(seal)) ?? [];
    const line = px(/--text-sm:\s*([\d.]+)rem/.exec(tokens)?.[1]) * 1.45;
    expect(Number(above) + line + Number(below)).toBeGreaterThanOrEqual(44);
    // O vão entre as fichas e a linha é de 8 px: a área não passa por cima de uma ficha.
    expect(Number(above)).toBeLessThanOrEqual(8);
  });
});
