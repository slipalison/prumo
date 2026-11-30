import { render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { BubbleChart, type Bubble } from "./BubbleChart";

/**
 * O desenho medido: o jsdom não tem `ResizeObserver` nem tamanho de caixa, e
 * sem a medida o gráfico põe os nomes dentro das bolhas. Aqui a medida existe,
 * para o arranjo dos nomes (com fio) rodar como no navegador.
 */
function measured(width: number, height: number) {
  vi.stubGlobal(
    "ResizeObserver",
    class {
      observe() {}
      disconnect() {}
    },
  );
  vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockReturnValue({
    x: 0,
    y: 0,
    left: 0,
    top: 0,
    width,
    height,
    right: width,
    bottom: height,
    toJSON: () => ({}),
  });
}

/** Uma nuvem de ativos parecidos (volatilidade e retorno perto), como os FIIs no risco × retorno. */
function cloud(count: number): Bubble[] {
  return Array.from({ length: count }, (_, i) => ({
    key: `a-${i}`,
    label: `ATIV${String(i).padStart(2, "0")}`,
    x: 10 + (i % 5) * 0.8,
    y: 5 + Math.floor(i / 5) * 1.2,
    weight: 1 + (i % 3),
    kind: "asset" as const,
    color: "var(--c-br_reits)",
  }));
}

const references: Bubble[] = [
  { key: "portfolio", label: "Sua carteira", x: 8, y: 6, kind: "portfolio" },
  { key: "benchmark", label: "Ibovespa", x: 30, y: 2, kind: "benchmark", color: "var(--series-context)" },
];

beforeEach(() => vi.restoreAllMocks());
afterEach(() => vi.unstubAllGlobals());

describe("risco × retorno medido", () => {
  it("com todos os nomes, quem não cabe ao lado ganha o nome longe, com fio, e todo nome fica por cima das bolhas", () => {
    measured(640, 400);
    render(<BubbleChart bubbles={[...cloud(15), ...references]} label="Resumo" allNames />);
    const chart = screen.getByRole("img", { name: "Resumo" });
    // Os nomes vão na camada de cima, um por marca, fora das bolhas.
    const names = [...chart.querySelectorAll("[data-label-for]")].map((el) => el.getAttribute("data-label-for"));
    expect(names).toHaveLength(17);
    expect(chart.querySelectorAll(".bubble .bubble__label")).toHaveLength(0);
    // A carteira e o Ibovespa, as referências do título, com a marca própria.
    expect(chart.querySelector("[data-label-for='portfolio']")).toHaveClass("is-reference");
    expect(chart.querySelector("[data-label-for='a-0']")).not.toHaveClass("is-reference");
    // A nuvem apertada pede fio para alguém, e o desenho mais alto.
    expect(chart.querySelectorAll(".bubble-chart__leaders line").length).toBeGreaterThan(0);
    expect(chart.closest(".bubble-chart")).toHaveClass("bubble-chart--tall");
    // Todos couberam: nada a avisar.
    expect(screen.queryByText(/não coube/)).not.toBeInTheDocument();
  });

  it("no desenho apertado demais, diz quantos nomes não couberam e onde achá-los", () => {
    measured(150, 90);
    render(<BubbleChart bubbles={cloud(20)} label="Resumo" allNames />);
    const note = screen.getByText(/não couberam|não coube/);
    expect(note).toHaveTextContent(/^\d+ (nome não coube|nomes não couberam): aparece no ponteiro e na tabela por ativo\.$/);
  });

  it("com a chave das cores, lista as classes embaixo do desenho", () => {
    measured(640, 400);
    render(
      <BubbleChart
        bubbles={cloud(3)}
        label="Resumo"
        allNames
        colorKey={[
          { key: "br_reits", label: "Fundos Imobiliários", color: "var(--c-br_reits)" },
          { key: "crypto", label: "Criptomoedas", color: "var(--c-crypto)" },
        ]}
      />,
    );
    const key = screen.getByRole("list", { name: "Cor de cada classe" });
    const items = within(key).getAllByRole("listitem");
    expect(items.map((item) => item.textContent)).toEqual(["Fundos Imobiliários", "Criptomoedas"]);
    expect(items[1]?.style.getPropertyValue("--bubble-color")).toBe("var(--c-crypto)");
  });

  it("sem todos os nomes, só os destaques e as referências levam o nome, e sem fio", () => {
    measured(640, 300);
    const bubbles = cloud(8).map((b, i) => ({ ...b, color: undefined, named: i < 2 }));
    render(<BubbleChart bubbles={[...bubbles, ...references]} label="Resumo" />);
    const chart = screen.getByRole("img", { name: "Resumo" });
    const names = [...chart.querySelectorAll("[data-label-for]")].map((el) => el.getAttribute("data-label-for")).sort();
    expect(names).toEqual(["a-0", "a-1", "benchmark", "portfolio"]);
    expect(chart.querySelector(".bubble-chart__leaders")).toBeNull();
    expect(chart.closest(".bubble-chart")).not.toHaveClass("bubble-chart--tall");
  });
});
