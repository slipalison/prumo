import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { IncomeMonth } from "../../api/incomeTypes";
import { createMoney, MASK_BRL } from "../../lib/money";
import { PrivacyContext } from "../../lib/privacy";
import { MonthlyBars } from "./MonthlyBars";

/** Três meses fictícios: um forte, um fraco e um com parte a receber. */
const MONTHS: IncomeMonth[] = [
  { month: "2025-12", received: 1580.4, upcoming: 0 },
  { month: "2026-01", received: 120, upcoming: 0 },
  { month: "2026-02", received: 300, upcoming: 210.55 },
];

/** Fevereiro de 2026 é o mês de hoje: dezembro e janeiro estão fechados. */
const TODAY = "2026-02-20";

function renderBars(hidden = false, goal: number | null = null) {
  return render(
    <PrivacyContext.Provider value={{ money: createMoney(hidden), toggle: () => undefined }}>
      <MonthlyBars months={MONTHS} today={TODAY} goal={goal} conclusion="Título do painel" />
    </PrivacyContext.Provider>,
  );
}

const barOf = (month: string) => screen.getByTestId(`income-bars-hit-${month}`).parentElement?.querySelector(".income-bars__received");

const tooltip = () => document.querySelector(".income-bars__tooltip");

describe("Mês a mês: o valor no ponteiro", () => {
  it("mostra o recebido do mês sob o ponteiro, na coluna inteira, e some ao sair", () => {
    renderBars();
    expect(tooltip()).toBeNull();
    // Sobre a própria barra (ela fica por cima da coluna).
    const bar = screen.getByTestId("income-bars-hit-2025-12").parentElement?.querySelector(".income-bars__received");
    fireEvent.pointerEnter(bar as Element);
    expect(tooltip()).toHaveTextContent("Dezembro de 2025");
    expect(tooltip()).toHaveTextContent(/Recebido\s*R\$\s1\.580,40/);
    expect(tooltip()).not.toHaveTextContent("A receber");
    // Mês fraco: a barra é baixa, mas a coluna inteira responde.
    fireEvent.pointerEnter(screen.getByTestId("income-bars-hit-2026-01"));
    expect(tooltip()).toHaveTextContent(/Recebido\s*R\$\s120,00/);
    fireEvent.pointerLeave(document.querySelector(".income-bars__svg") as Element);
    expect(tooltip()).toBeNull();
  });

  it("as colunas dos meses cobrem o gráfico de ponta a ponta, sem vão entre elas", () => {
    renderBars();
    const hits = MONTHS.map((m) => screen.getByTestId(`income-bars-hit-${m.month}`));
    const n = (el: Element, attr: string) => Number(el.getAttribute(attr));
    for (let i = 1; i < hits.length; i++) {
      const before = hits[i - 1] as Element;
      expect(n(before, "x") + n(before, "width")).toBeCloseTo(n(hits[i] as Element, "x"));
    }
    // Cada coluna é mais larga que a barra que leva.
    const bar = hits[0]?.parentElement?.querySelector(".income-bars__received") as Element;
    expect(n(hits[0] as Element, "width")).toBeGreaterThan(n(bar, "width"));
  });

  it("traz o a receber quando há", () => {
    renderBars();
    fireEvent.pointerEnter(screen.getByTestId("income-bars-hit-2026-02"));
    expect(tooltip()).toHaveTextContent(/Recebido\s*R\$\s300,00/);
    expect(tooltip()).toHaveTextContent(/A receber\s*R\$\s210,55/);
  });

  it("no toque, o mês tocado abre a caixa", () => {
    renderBars();
    fireEvent.pointerDown(screen.getByTestId("income-bars-hit-2026-01"));
    expect(tooltip()).toHaveTextContent(/R\$\s120,00/);
  });

  it("com os valores ocultos, a caixa mostra a máscara", () => {
    renderBars(true);
    fireEvent.pointerEnter(screen.getByTestId("income-bars-hit-2025-12"));
    expect(tooltip()).toHaveTextContent(MASK_BRL);
    expect(tooltip()).not.toHaveTextContent(/R\$\s*\d/);
  });

  it("a caixa é só para quem vê: o leitor de tela tem a tabela", () => {
    renderBars();
    fireEvent.pointerEnter(screen.getByTestId("income-bars-hit-2025-12"));
    expect(tooltip()).toHaveAttribute("aria-hidden", "true");
    expect(screen.getByRole("table", { name: /Renda líquida por mês/ })).toBeInTheDocument();
  });
});

describe("Mês a mês: cinza por padrão, cor só no que sustenta o título", () => {
  it("com meta, só o mês fechado que chegou a ela fica em destaque; o mês de hoje não conta", () => {
    renderBars(false, 300);
    expect(barOf("2025-12")).toHaveClass("is-focus");
    expect(barOf("2026-01")).not.toHaveClass("is-focus");
    // Fevereiro chega a 300 recebidos, mas ainda não fechou.
    expect(barOf("2026-02")).not.toHaveClass("is-focus");
    expect(screen.getByText("Chegou à meta")).toBeInTheDocument();
    // A meta é uma referência com o rótulo na própria linha, sem item de legenda.
    expect(document.querySelector(".income-bars__goal-label")).toHaveTextContent(/meta R\$\s300,00/);
    expect(screen.queryByText("Meta mensal")).toBeNull();
  });

  it("sem meta, nada em destaque e o valor do maior e do menor mês fechado vai escrito na barra", () => {
    renderBars();
    expect(document.querySelectorAll(".income-bars__received.is-focus")).toHaveLength(0);
    expect(screen.queryByText("Chegou à meta")).toBeNull();
    const values = [...document.querySelectorAll(".income-bars__value")].map((v) => v.textContent);
    expect(values).toEqual([expect.stringMatching(/R\$\s1,6\smil/), expect.stringMatching(/R\$\s120,00/)]);
  });

  it("o resumo do leitor de tela começa pelo título; com o olho fechado, sem valor", () => {
    renderBars(true);
    const img = screen.getByRole("img");
    expect(img.getAttribute("aria-label")).toMatch(/^Título do painel\. Renda dos últimos 12 meses/);
    expect(img.getAttribute("aria-label")).not.toMatch(/R\$\s*\d/);
    for (const value of document.querySelectorAll(".income-bars__value")) expect(value).toHaveTextContent(MASK_BRL);
  });

  it("o eixo marca números redondos a partir do zero", () => {
    renderBars();
    const ticks = [...document.querySelectorAll(".income-bars__axis")].map((t) => t.textContent).slice(0, 3);
    expect(ticks[0]).toBe("0");
    expect(ticks.slice(1)).toEqual([expect.stringMatching(/R\$\s1\smil/), expect.stringMatching(/R\$\s2\smil/)]);
  });
});
