import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { HeatYear } from "../../api/incomeHistoryTypes";
import type { IncomeMonth } from "../../api/incomeTypes";
import { createMoney, MASK_BRL } from "../../lib/money";
import { PrivacyContext } from "../../lib/privacy";
import { IncomeHeatmap } from "./IncomeHeatmap";
import { MonthlyBars } from "./MonthlyBars";
import { barAnchor } from "./useBarPointer";

const MONTHS: IncomeMonth[] = [
  { month: "2025-12", received: 1580.4, upcoming: 0 },
  { month: "2026-01", received: 120, upcoming: 0 },
  { month: "2026-02", received: 300, upcoming: 210.55 },
];

function withMoney(node: React.ReactNode, hidden = false) {
  return <PrivacyContext.Provider value={{ money: createMoney(hidden), toggle: () => undefined }}>{node}</PrivacyContext.Provider>;
}

const tooltip = () => document.querySelector(".income-bars__tooltip");

describe("Mês a mês: o teclado e o destaque", () => {
  it("é uma parada de Tab: a primeira seta acende o mês mais recente e as seguintes andam pelos meses", () => {
    render(withMoney(<MonthlyBars months={MONTHS} today="2026-02-20" conclusion="Título" />));
    const chart = screen.getByRole("img");
    expect(chart).toHaveAttribute("tabindex", "0");
    fireEvent.focus(chart);
    fireEvent.keyDown(chart, { key: "ArrowLeft" });
    expect(tooltip()).toHaveTextContent("Fevereiro de 2026");
    fireEvent.keyDown(chart, { key: "ArrowLeft" });
    expect(tooltip()).toHaveTextContent("Janeiro de 2026");
    fireEvent.keyDown(chart, { key: "Home" });
    expect(tooltip()).toHaveTextContent("Dezembro de 2025");
    fireEvent.keyDown(chart, { key: "ArrowLeft" });
    expect(tooltip()).toHaveTextContent("Dezembro de 2025");
    fireEvent.keyDown(chart, { key: "End" });
    expect(tooltip()).toHaveTextContent("Fevereiro de 2026");
    fireEvent.keyDown(chart, { key: "ArrowRight" });
    expect(tooltip()).toHaveTextContent("Fevereiro de 2026");
    fireEvent.keyDown(chart, { key: "Escape" });
    expect(tooltip()).toBeNull();
    fireEvent.keyDown(chart, { key: "ArrowRight" });
    expect(tooltip()).toHaveTextContent("Fevereiro de 2026");
    fireEvent.keyDown(chart, { key: "a" });
    fireEvent.blur(chart);
    expect(tooltip()).toBeNull();
  });

  it("o mês apontado leva a marca ativa (os outros recuam pelo CSS) e o balão não mostra valor com o olho fechado", () => {
    render(withMoney(<MonthlyBars months={MONTHS} today="2026-02-20" />, true));
    fireEvent.pointerEnter(screen.getByTestId("income-bars-hit-2026-01"));
    const active = document.querySelectorAll(".chart-mark.is-active");
    expect(active).toHaveLength(1);
    expect(active[0]?.querySelector('[data-testid="income-bars-hit-2026-01"]')).not.toBeNull();
    expect(tooltip()).toHaveTextContent(MASK_BRL);
    expect(tooltip()).not.toHaveTextContent(/R\$\s*\d/);
  });

  it("o balão abre ao lado da barra e vira para a esquerda da metade em diante", () => {
    const start = barAnchor(100, 40, 1000);
    expect(start.flip).toBe(false);
    expect(start.left).toBeCloseTo(14);
    const end = barAnchor(800, 40, 1000);
    expect(end.flip).toBe(true);
    expect(end.left).toBeCloseTo(80);
  });
});

const YEARS: HeatYear[] = [2025, 2026].map((year) => ({
  year,
  months: Array.from({ length: 12 }, (_, index) => ({ amount: index * 10, upcoming: 0, dy: null, yoc: null })),
  total: { amount: 660, upcoming: 0, dy: null, yoc: null },
})) as unknown as HeatYear[];

describe("Mapa de calor: apontar acende a linha e a coluna", () => {
  it("marca o cruzamento e o desliga ao sair", () => {
    render(withMoney(<IncomeHeatmap years={YEARS} metric="amount" context="pela data de pagamento, líquidos" />));
    const table = screen.getByRole("table");
    const cells = table.querySelectorAll("tbody tr:first-child td");
    fireEvent.pointerEnter(cells[3] as Element);
    expect(table).toHaveAttribute("data-pointing");
    // A linha inteira (12 meses + o total) e a mesma coluna no outro ano.
    expect(table.querySelectorAll("td.is-cross")).toHaveLength(13 + 1);
    expect(table.querySelectorAll("th.is-cross")).toHaveLength(2);
    fireEvent.pointerLeave(table);
    expect(table).not.toHaveAttribute("data-pointing");
    expect(table.querySelectorAll(".is-cross")).toHaveLength(0);
  });
});
