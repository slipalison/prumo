import { readdirSync, readFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { describe, expect, it } from "vitest";

/*
 * Dourado só para dinheiro e ação principal (design-engineer, 2026-12-09): em
 * Objetivos, o dourado de cada faixa é o "Faltam". A meta do cabeçalho e os
 * números e barras do placar ficam na tinta do texto. Sem leiaute no jsdom, o
 * teste lê a regra.
 */

const css = readFileSync(resolve(__dirname, "../../styles/objectives.css"), "utf8").replaceAll(/\/\*[\s\S]*?\*\//g, "");

/** O corpo da regra de um seletor exato. */
function rule(selector: string): string {
  const at = css.indexOf(`${selector} {`);
  expect(at, selector).toBeGreaterThanOrEqual(0);
  return css.slice(at, css.indexOf("}", at));
}

describe("Objetivos: onde vai o dourado", () => {
  it("o Faltam da faixa continua dourado: é o ponto focal", () => {
    expect(rule(".objective-band__amount")).toMatch(/color:\s*var\(--gold-text\)/);
  });

  it("a meta no cabeçalho da faixa fica na tinta do texto", () => {
    expect(rule(".objective-card__target strong")).toMatch(/color:\s*var\(--text\)/);
  });

  it("o placar não usa dourado: números, nome e barra neutros", () => {
    const board = css.slice(css.indexOf(".objective-score"));
    expect(board).not.toMatch(/gold/);
    expect(rule(".objective-score__fill")).toMatch(/var\(--text(-muted)?\)/);
  });
});

/** Todo CSS do app, sem os comentários. */
function allCss(dir: string): Array<{ file: string; text: string }> {
  return readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const path = join(dir, entry.name);
    if (entry.isDirectory()) return allCss(path);
    return entry.name.endsWith(".css") ? [{ file: path, text: readFileSync(path, "utf8").replaceAll(/\/\*[\s\S]*?\*\//g, "") }] : [];
  });
}

/*
 * O anel de foco (revisão do design-engineer, C1): `--focus-ring` é uma cor,
 * não uma sombra. `box-shadow: var(--focus-ring)` é declaração inválida, cai,
 * e com o `outline: none` ao lado o foco de teclado some.
 */
describe("Objetivos: o anel de foco", () => {
  it("o nome no placar, as faixas e o título das conquistas mostram o contorno pelo teclado", () => {
    expect(rule(".objective-score__jump:focus-visible")).toMatch(/outline:\s*2px solid var\(--focus-ring\);\s*outline-offset:\s*2px/);
    const ring = /\.objective-band:focus-visible,\s*#objectives-achieved:focus-visible\s*\{\s*outline:\s*2px solid var\(--focus-ring\);\s*outline-offset:\s*2px;/;
    expect(css).toMatch(ring);
    // O contorno some só no foco que não é de teclado (o pulo do placar pelo toque ou pelo mouse).
    expect(css).toMatch(/\.objective-band:focus:not\(:focus-visible\),\s*#objectives-achieved:focus:not\(:focus-visible\)\s*\{\s*outline:\s*none;/);
    expect(css).not.toMatch(/\.objective-band:focus\s*\{/);
    expect(css).not.toMatch(/#objectives-achieved:focus\s*\{/);
  });

  it("nenhum CSS do app usa --focus-ring sozinho como sombra (como cor dentro de uma sombra, pode)", () => {
    const wrong = allCss(resolve(__dirname, "../..")).filter(({ text }) => /box-shadow:\s*var\(--focus-ring\)\s*[;}]/.test(text));
    expect(wrong.map((f) => f.file)).toEqual([]);
  });
});
