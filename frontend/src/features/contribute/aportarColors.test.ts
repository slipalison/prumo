import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";

/*
 * Dourado só para dinheiro e ação principal (design-engineer, 2026-12-09): no
 * Aportar reorganizado pela frente C, os números novos e as ações repetidas
 * por linha ficam na tinta do texto; o dourado suave marca só o caminho
 * escolhido na tabela, como no seletor. Sem leiaute no jsdom, o teste lê a regra.
 */

const css = readFileSync(resolve(__dirname, "../../styles/contribute.css"), "utf8").replaceAll(/\/\*[\s\S]*?\*\//g, "");

/** O corpo da regra de um seletor exato. */
function rule(selector: string): string {
  const at = css.indexOf(`${selector} {`);
  expect(at, selector).toBeGreaterThanOrEqual(0);
  return css.slice(at, css.indexOf("}", at));
}

describe("Aportar: onde vai o dourado", () => {
  it("os dois números do Valor e Tempo ficam na tinta do texto", () => {
    expect(rule(".path-headline__figure")).not.toMatch(/gold/);
  });

  it("Estudar e Adicionar, repetidos em cada membro, ficam neutros", () => {
    expect(rule(".study-line__actions .link-btn")).toMatch(/color:\s*var\(--text\)/);
  });

  it("na tabela dos caminhos, só a linha do seletor ganha o dourado suave", () => {
    expect(rule(".same-paths__table tbody tr.is-current > *")).toMatch(/gold/);
    expect(css).not.toMatch(/\.same-paths__table tbody tr:not\(\.is-current\)[^{]*\{[^}]*gold/);
  });
});
