import { readFileSync } from "node:fs";
import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { YearBars, type YearBar } from "./YearBars";

const FILE = "./fundamentalsHistory.css";
const css = readFileSync(new URL(FILE, import.meta.url), "utf8");

const barsOf = (values: ReadonlyArray<number | null>): YearBar[] =>
  values.map((value, i) => ({ year: 2026 - values.length + i, value, text: value === null ? "sem número" : `R$ ${value} mi`, title: "" }));

function draw(values: ReadonlyArray<number | null>) {
  const { container } = render(<YearBars bars={barsOf(values)} label="O resumo" indicator="Lucro" />);
  const columns = [...container.querySelectorAll<HTMLElement>(".year-bars__col")];
  const value = container.querySelector<HTMLElement>(".year-bars__value");
  return { columns, value };
}

describe("YearBars: o número do ano em destaque nunca cai em cima de uma barra", () => {
  it("negativo: fica numa faixa própria, embaixo de todas as barras e acima dos anos", () => {
    const { columns, value } = draw([180, 60, -85, -210, -140]);
    expect(value).toHaveTextContent("R$ -140 mi");
    expect(value?.closest(".year-bars__down, .year-bars__bar")).toBeNull();
    // A faixa existe em todas as colunas: sem isso, cada uma teria a linha do zero numa altura.
    for (const column of columns) expect([...column.children].map((part) => part.className.split(" ")[0])).toEqual(["year-bars__up", "year-bars__down", "year-bars__lane", "year-bars__year"]);
    expect(columns.at(-1)?.querySelector(".year-bars__lane")).toContainElement(value);
    // A faixa não encolhe com as barras e cabe a linha do número.
    expect(css).toMatch(/\.year-bars__lane \{[^}]*flex: none;\s*height: calc\(1\.5em \+ 2px\);/);
    expect(css).toMatch(/\.year-bars__value\.is-below \{\s*top: 2px;\s*margin: 0;\s*line-height: 1\.5;/);
  });

  it("positivo: em cima da barra dele, ou no alto do desenho quando há uma mais alta por perto", () => {
    expect(draw([50, 60, 80, 90, 100]).value?.style.bottom).toBe("100%");
    // A mais alta está longe: o número continua junto da barra dele.
    expect(draw([100, 40, 40, 50]).value?.style.bottom).toBe("50%");
    expect(draw([100, 40, 80, 50]).value?.style.bottom).toBe("100%");
    // O último ano sem número: o destaque é o anterior, e o de cima não ganha faixa embaixo.
    const { columns, value } = draw([100, -20, 40, null]);
    expect(value).toHaveTextContent("R$ 40 mi");
    expect(columns.at(-2)).toContainElement(value);
    expect(document.querySelectorAll(".year-bars__lane")).toHaveLength(0);
  });

  it("os números de todos os anos continuam na tabela do leitor de tela", () => {
    draw([10, null, -5]);
    expect(screen.getAllByRole("row").slice(1).map((row) => row.textContent)).toEqual(["2023R$ 10 mi", "2024sem número", "2025R$ -5 mi"]);
  });
});
