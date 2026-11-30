import { render } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { niceScale } from "../../lib/chartScale";
import { LineChart, type ChartSeries } from "./LineChart";

const DATES = ["2026-01-30", "2026-02-27", "2026-03-31", "2026-04-30"];

function chart(values: Array<number | null>, extra: Partial<React.ComponentProps<typeof LineChart>> = {}) {
  const series: ChartSeries[] = [{ key: "a", label: "A", color: "var(--series-context)", values }];
  return render(<LineChart dates={DATES} series={series} format={(v) => String(v)} label="Série de teste" {...extra} />);
}

describe("LineChart", () => {
  it("o ponto que não encosta em nenhum outro leva uma bolinha (a linha não o desenha)", () => {
    // O mês de fevereiro e o de abril ficaram sem dado: janeiro e março estão sozinhos, e abril não existe.
    const { container } = chart([1, null, 3, null]);
    expect(container.querySelectorAll(".chart__dot")).toHaveLength(2);
  });

  it("dois pontos vizinhos formam linha e não levam bolinha", () => {
    const { container } = chart([1, 2, null, null]);
    expect(container.querySelectorAll(".chart__dot")).toHaveLength(0);
  });

  it("uma série de um ponto só continua com a bolinha no meio", () => {
    const { container } = render(
      <LineChart
        dates={["2026-01-30"]}
        series={[{ key: "a", label: "A", color: "var(--series-context)", values: [5] }]}
        format={(v) => String(v)}
        label="Um ponto"
      />,
    );
    const dot = container.querySelector<HTMLElement>(".chart__dot");
    expect(dot).not.toBeNull();
    expect(dot?.style.left).toBe("50%");
  });

  it("a escala dada vale no lugar da que cabe nos dados (gráficos lado a lado na mesma escala)", () => {
    const wide = niceScale([0, 100], { includeZero: true });
    const { container } = chart([1, 2, 3, 4], { scale: wide, formatTick: (v) => `${v}%` });
    const ticks = [...container.querySelectorAll(".chart__tick")].map((tick) => tick.textContent);
    expect(ticks).toEqual(wide.ticks.map((t) => `${t}%`));
    // Sem a escala dada, o eixo cabe nos dados e não chega a 100.
    const fitted = chart([1, 2, 3, 4], { formatTick: (v) => `${v}%` });
    expect(fitted.container.querySelectorAll(".chart__tick").length).toBeGreaterThan(0);
    expect(fitted.container.textContent).not.toContain("100%");
  });
});
