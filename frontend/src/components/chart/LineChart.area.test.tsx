import { render } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { LineChart, type ChartSeries } from "./LineChart";

const DATES = ["2026-03-02", "2026-03-03", "2026-03-04", "2026-03-05", "2026-03-06"];
const format = (v: number) => `${v}%`;

function series(values: Array<number | null>, area = true): ChartSeries[] {
  return [{ key: "own", label: "Sua carteira", color: "var(--series-portfolio)", area, values }];
}

describe("LineChart: marcas e área", () => {
  it("desenha as marcas numeradas na posição da data, só para quem vê", () => {
    const { container } = render(
      <LineChart
        dates={DATES}
        series={series([0, -2, -4, -1, 0])}
        format={format}
        zeroLine
        label="Queda"
        marks={[
          { key: "peak", index: 0, value: 0, text: "1", color: "var(--series-portfolio)" },
          { key: "trough", index: 2, value: -4, text: "2", color: "var(--series-portfolio)" },
        ]}
      />,
    );
    const marks = [...container.querySelectorAll<HTMLElement>(".chart__mark")];
    expect(marks.map((m) => m.textContent)).toEqual(["1", "2"]);
    expect(marks.every((m) => m.getAttribute("aria-hidden") === "true")).toBe(true);
  });

  it("sem marcas, nada é desenhado por cima", () => {
    const { container } = render(<LineChart dates={DATES} series={series([0, -1, -2, -1, 0])} format={format} label="Queda" />);
    expect(container.querySelector(".chart__mark")).toBeNull();
  });

  it("a área preenche só o trecho que a série tem (carteira mais nova que a janela)", () => {
    const withGap = render(<LineChart dates={DATES} series={series([null, null, 0, -2, -1])} format={format} label="a" />);
    // A linha e a área.
    expect(withGap.container.querySelectorAll('g[data-series="own"] path')).toHaveLength(2);
    // Buraco no meio: sem área, só a linha.
    const hole = render(<LineChart dates={DATES} series={series([0, null, -2, -1, 0])} format={format} label="b" />);
    expect(hole.container.querySelectorAll('g[data-series="own"] path')).toHaveLength(1);
    // Série vazia: nem linha nem área.
    const empty = render(<LineChart dates={DATES} series={series([null, null, null, null, null])} format={format} label="c" />);
    expect(empty.container.querySelectorAll('g[data-series="own"] path')).toHaveLength(0);
  });
});
