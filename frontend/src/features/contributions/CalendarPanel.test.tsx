import { screen, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { ContributionHistoryMonth } from "../../api/contributionsTypes";
import { HIDE_VALUES_KEY } from "../../lib/privacy";
import { VIEW_CHOICE_PREFIX } from "../../lib/viewChoice";
import { historyMonth, sampleOverview } from "../../test/contributionsOverview";
import { renderWithProviders } from "../../test/render";
import { CalendarPanel } from "./CalendarPanel";

/*
 * O Calendário de Carteira › Aportes, sozinho: o mapa de calor e o "Ano por
 * mês", nas duas métricas, com o mês sem aporte, o só de retirada, o de fora
 * do livro e o mês em curso. FICTÍCIO: hoje é 25/11/2026.
 */

const read = (element: Element | null) => (element?.textContent ?? "").replaceAll("\u00a0", " ");

/** De mar/2025 a nov/2026: um mês sem nada, um só de retirada, e novembro em curso. */
const HISTORY: ContributionHistoryMonth[] = [
  historyMonth("2025-03", 1_000),
  historyMonth("2025-04", 0),
  historyMonth("2025-05", 0, { withdrawn: 300 }),
  historyMonth("2026-01", 2_000, { contributions: 2 }),
  historyMonth("2026-11", 50, { until: "2026-11-25" }),
];

function show(history: ContributionHistoryMonth[] = HISTORY) {
  return renderWithProviders(<CalendarPanel overview={sampleOverview({ history })} />);
}

/** As células de um ano (sem o nome do ano), na ordem de jan a dez e o total. */
const yearCells = (year: string) => {
  const row = within(screen.getByRole("table")).getByRole("row", { name: new RegExp(`^${year}`) });
  return within(row).getAllByRole("cell");
};

describe("Calendário: o mapa de calor", () => {
  it("um ano por linha, do mais novo; cada mês diz o que houve, para quem vê e para quem ouve", () => {
    show();
    expect(read(screen.getByRole("heading", { level: 2 }))).toBe("Você aportou em 3 dos 5 meses desde mar/2025");
    const table = screen.getByRole("table", { name: "Aportado em reais, por mês e ano" });
    expect(within(table).getAllByRole("rowheader").map((th) => read(th))).toEqual(["2026", "2025"]);
    const year2025 = yearCells("2025");
    // Fevereiro de 2025 é de antes do livro: nada escrito, e quem ouve sabe por quê.
    expect(read(year2025[1]?.querySelector("[aria-hidden]") ?? null)).toBe("");
    expect(read(year2025[1]?.querySelector(".sr-only") ?? null)).toBe("fora do livro");
    expect(year2025[1]).toHaveClass("is-out");
    expect(read(year2025[2]?.querySelector("[aria-hidden]") ?? null)).toBe("R$ 1 mil");
    expect(year2025[2]?.getAttribute("title")?.replaceAll("\u00a0", " ")).toBe("março de 2025: 1 aporte, aportado R$ 1.000,00");
    expect(read(year2025[3]?.querySelector("[aria-hidden]") ?? null)).toBe("–");
    expect(read(year2025[3]?.querySelector(".sr-only") ?? null)).toBe("sem aporte");
    // Mês só de retirada: o líquido negativo, com a borda tracejada.
    expect(year2025[4]).toHaveClass("is-withdrawal");
    expect(read(year2025[4]?.querySelector("[aria-hidden]") ?? null)).toBe("−R$ 300");
    expect(read(year2025[4]?.querySelector(".sr-only") ?? null)).toBe("0 aportes, aportado R$ 0,00, retiradas R$ 300,00, líquido −R$ 300,00");
    expect(read(year2025[12] ?? null)).toBe("R$ 1 mil");
    // O mês de hoje leva a marca de em curso.
    const year2026 = yearCells("2026");
    expect(read(year2026[10]?.querySelector("[aria-hidden]") ?? null)).toBe("R$ 50,00*");
    expect(read(year2026[10]?.querySelector(".sr-only") ?? null)).toBe("1 aporte, aportado R$ 50,00, mês em curso");
  });

  it("na métrica Aportes, a contagem em cada mês e no total", async () => {
    const { user } = show();
    await user.click(screen.getByRole("button", { name: "Aportes" }));
    expect(screen.getByRole("table", { name: "Quantidade de aportes, por mês e ano" })).toBeInTheDocument();
    const year2026 = yearCells("2026");
    expect(read(year2026[0]?.querySelector("[aria-hidden]") ?? null)).toBe("2");
    expect(read(year2026[12] ?? null)).toBe("3 aportes");
  });
});

describe("Calendário: Ano por mês", () => {
  it("os mesmos números sem cor, em reais com centavos; a escolha fica lembrada", async () => {
    const { user } = show();
    await user.click(screen.getByRole("button", { name: "Ano por mês" }));
    expect(window.localStorage.getItem(`${VIEW_CHOICE_PREFIX}aportes.calendario`)).toBe("table");
    const table = screen.getByRole("table", { name: "Aportado em reais, por ano e por mês" });
    expect(within(table).getAllByRole("columnheader").map((th) => read(th))).toEqual(["Ano", "jan", "fev", "mar", "abr", "mai", "jun", "jul", "ago", "set", "out", "nov", "dez", "Total"]);
    const year2025 = yearCells("2025").map((td) => read(td));
    expect(year2025.slice(0, 6)).toEqual(["", "", "R$ 1.000,00", "–", "−R$ 300,00", ""]);
    expect(year2025[12]).toBe("R$ 1.000,00");
    // Sem aporte (só retirada, ou nada) a célula fica apagada.
    expect(yearCells("2025")[4]).toHaveClass("is-empty");
    expect(yearCells("2025")[2]).not.toHaveClass("is-empty");
    await user.click(screen.getByRole("button", { name: "Aportes" }));
    expect(screen.getByRole("table", { name: "Quantidade de aportes, por ano e por mês" })).toBeInTheDocument();
    expect(yearCells("2026").map((td) => read(td))).toEqual(["2", "", "", "", "", "", "", "", "", "", "1", "", "3"]);
  });

  it("com o olho fechado, nenhum valor; as contagens ficam", async () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    window.localStorage.setItem(`${VIEW_CHOICE_PREFIX}aportes.calendario`, "table");
    const { user } = show();
    expect(screen.getByRole("table").textContent).not.toMatch(/R\$\s*\d/);
    await user.click(screen.getByRole("button", { name: "Aportes" }));
    expect(read(yearCells("2026")[12] ?? null)).toBe("3");
  });
});

describe("Calendário: sem aporte", () => {
  it("o aviso, e o subtítulo diz desde a primeira compra", () => {
    show([]);
    expect(read(screen.getByRole("heading", { level: 2 }))).toBe("Nenhum aporte ainda");
    expect(screen.getByText("Nenhum aporte com esses filtros.")).toBeInTheDocument();
    expect(screen.getByRole("region", { name: "Nenhum aporte ainda" })).toHaveAccessibleDescription("Todos os meses desde a primeira compra, com os filtros; não segue o período");
  });
});
