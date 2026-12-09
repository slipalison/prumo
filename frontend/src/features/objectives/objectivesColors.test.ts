import { readFileSync } from "node:fs";
import { resolve } from "node:path";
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
    expect(rule(".objective-score__fill")).toMatch(/var\(--text\)/);
  });
});
