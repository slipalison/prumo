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

describe("YearBars: o número do ano em destaque se lê como dele, sem cobrir barra nem ano", () => {
  /** O número na faixa entre as barras e os anos, na coluna `at`, em cima do ano dele em destaque. */
  function expectLane({ columns, value }: ReturnType<typeof draw>, at: number) {
    expect(columns[at]?.querySelector(".year-bars__lane")).toContainElement(value);
    expect(value?.nextElementSibling ?? value?.parentElement?.nextElementSibling).toHaveClass("year-bars__year", "is-focus");
    expect(columns.flatMap((column, i) => (column.querySelector(".year-bars__year.is-focus") ? [i] : []))).toEqual([at]);
    // A faixa existe em todas as colunas: sem isso, cada uma teria a linha do zero numa altura.
    for (const column of columns) expect([...column.children].slice(-2).map((part) => part.className.split(" ")[0])).toEqual(["year-bars__lane", "year-bars__year"]);
  }

  it("negativo: na faixa entre as barras e os anos, colado no ano dele", () => {
    const drawn = draw([180, 60, -85, -210, -140]);
    expect(drawn.value).toHaveTextContent("R$ -140 mi");
    expectLane(drawn, 4);
  });

  it("positivo com vizinha mais alta: na mesma faixa, nunca em cima da barra da outra", () => {
    const lower = draw([40, 60, 160, 200, 90]);
    expect(lower.value).toHaveTextContent("R$ 90 mi");
    expectLane(lower, 4);
    // Por pouco também: em cima das duas, o número pareceria da mais alta.
    expectLane(draw([40, 60, 160, 200, 190]), 4);
    // A duas colunas de distância, o número ainda alcança a barra.
    expectLane(draw([100, 40, 80, 50]), 3);
    expectLane(draw([50, -40, 120, 30]), 3);
  });

  it("o maior da vizinhança: em cima da barra dele, sem faixa", () => {
    for (const [values, bottom] of [
      [[50, 60, 80, 90, 100], "100%"],
      [[100, 40, 40, 50], "50%"],
    ] as const) {
      const { columns, value } = draw(values);
      expect(columns.at(-1)?.querySelector(".year-bars__up")).toContainElement(value);
      expect(value?.style.bottom).toBe(bottom);
      expect(columns.filter((column) => column.querySelector(".year-bars__lane, .is-focus.year-bars__year"))).toHaveLength(0);
    }
  });

  it("o último ano sem número: o destaque é o anterior, e o ano dele não some na coluna estreita", () => {
    const drawn = draw([100, 90, 40, null]);
    expect(drawn.value).toHaveTextContent("R$ 40 mi");
    expectLane(drawn, 2);
    expect(drawn.columns.map((column) => column.classList.contains("is-minor"))).toEqual([false, true, false, true]);
    // Sem número nenhum, vale o ano mais novo.
    expect(draw([null, null, null]).columns.map((column) => column.classList.contains("is-minor"))).toEqual([false, true, false]);
  });

  it("a faixa não encolhe com as barras, cabe a linha do número e fica mais perto do ano", () => {
    expect(css).toMatch(/\.year-bars__lane \{[^}]*flex: none;\s*height: calc\(1\.5em \+ 4px\);/);
    expect(css).toMatch(/\.year-bars__lane > \.year-bars__value \{\s*top: 4px;\s*margin: 0;\s*line-height: 1\.5;/);
    expect(css).toMatch(/\.year-bars__plot\.has-lane \.year-bars__year \{\s*margin-top: 0;/);
  });

  it("os números de todos os anos continuam na tabela do leitor de tela", () => {
    draw([10, null, -5]);
    expect(screen.getAllByRole("row").slice(1).map((row) => row.textContent)).toEqual(["2023R$ 10 mi", "2024sem número", "2025R$ -5 mi"]);
  });
});
