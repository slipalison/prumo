import { fireEvent, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { ContributionMonth, ContributionsOverview } from "../../api/contributionsTypes";
import { HIDE_VALUES_KEY } from "../../lib/privacy";
import { VIEW_CHOICE_PREFIX } from "../../lib/viewChoice";
import { objectiveReference } from "../../test/contributionsHandlers";
import { historyMonth, overviewMonth, sampleOverview } from "../../test/contributionsOverview";
import { renderWithProviders } from "../../test/render";
import { RhythmPanel } from "./RhythmPanel";

/*
 * Mês a mês de Carteira › Aportes, sozinho: as três visões, o Recorte
 * (intervalo, agrupar, comparar) e o gráfico pelo teclado e pelo ponteiro.
 * FICTÍCIO: doze meses até 25/11/2026.
 */

/** O texto como a pessoa lê (o espaço fixo do R$ vira espaço comum). */
const read = (element: Element | null) => (element?.textContent ?? "").replaceAll("\u00a0", " ");

const NAMES: Record<string, string> = { "p-1": "Minha carteira", "p-2": "Reserva" };
const PORTFOLIOS = { names: (id: string) => NAMES[id] ?? id, colorOf: (id: string) => (id === "p-1" ? "var(--cat-1)" : "var(--cat-2)") };

/** Os doze meses do período: dez/2025, fev, mai e nov/2026 (parcial) com compra; fev com retirada. */
function months(): ContributionMonth[] {
  const filled: Record<string, ContributionMonth> = {
    "2025-12": overviewMonth("2025-12", 1_000, { by_class: { br_reits: 1_000 }, by_portfolio: { "p-1": 1_000 } }),
    "2026-02": overviewMonth("2026-02", 3_000, { withdrawn: 500, by_class: { br_reits: 2_000, br_stocks: 1_000 }, by_portfolio: { "p-1": 2_000, "p-2": 1_000 } }),
    "2026-05": overviewMonth("2026-05", 2_000, { by_class: { fixed_income: 2_000 }, by_portfolio: { "p-2": 2_000 } }),
    "2026-11": overviewMonth("2026-11", 3_000, { until: "2026-11-25", by_class: { br_reits: 3_000 }, by_portfolio: { "p-1": 3_000 } }),
  };
  const keys = ["2025-12", ...Array.from({ length: 11 }, (_, i) => `2026-${String(i + 1).padStart(2, "0")}`)];
  return keys.map((key) => filled[key] ?? overviewMonth(key, 0, { by_class: {}, by_portfolio: {} }));
}

function overview(patch: Partial<ContributionsOverview> = {}): ContributionsOverview {
  const base = sampleOverview();
  return sampleOverview({
    months: months(),
    totals: { ...base.totals, contributions: 4, bought: 9_000, withdrawn: 500, net: 8_500, mean: 2_250, months_with: 4 },
    ...patch,
  });
}

function show(data: ContributionsOverview = overview(), portfolios: typeof PORTFOLIOS | null = null) {
  return renderWithProviders(<RhythmPanel overview={data} portfolios={portfolios} />);
}

const title = () => read(screen.getByRole("heading", { level: 2 }));
/** O nome acessível lido como a pessoa lê (o espaço fixo do R$ vira espaço comum). */
const named = (text: string) => (name: string) => name.replaceAll("\u00a0", " ") === text;
const legend = () => read(screen.getByRole("list", { name: "Legenda" }));
const legendItems = () => within(screen.getByRole("list", { name: "Legenda" })).getAllByRole("listitem").map((li) => read(li));
const tooltip = (container: HTMLElement) => container.querySelector(".chart__tooltip");

afterEach(() => vi.restoreAllMocks());

describe("Mês a mês: as barras e o Recorte", () => {
  it("por mês: o título conta os meses e diz o maior; a legenda traz retiradas, o líquido e a média", () => {
    show();
    expect(title()).toBe("Você aportou em 4 dos 12 meses; o maior foi fev/2026, com R$ 3 mil");
    expect(legendItems()).toEqual(["Compras", "Retiradas", "Líquido do mês", "Média do período"]);
    expect(read(screen.getByRole("table"))).toContain("nov/2026 (até 25/11)");
  });

  it("por ano: os anos no título, no subtítulo e na tabela, com o ano parcial marcado", async () => {
    const { user } = show();
    await user.click(screen.getByRole("button", { name: "Ano" }));
    expect(title()).toBe("Você aportou em 2 dos 2 anos; o maior foi 2026, com R$ 8 mil");
    expect(screen.getByRole("region", { name: named(title()) })).toHaveAccessibleDescription("Compras por ano acima do zero e retiradas abaixo, de dez/2025 a nov/2026");
    const rows = within(screen.getByRole("table")).getAllByRole("rowheader").map((th) => read(th));
    expect(rows).toEqual(["2025", "2026 (até 25/11)"]);
    expect(screen.getByRole("table", { name: "Compras, retiradas e líquido por ano, em 12 meses" })).toBeInTheDocument();
  });

  it("agrupar por classe: uma cor por classe, do maior total ao menor, e sem Comparar com", async () => {
    const { user, container } = show();
    await user.click(screen.getByRole("button", { name: "Classe" }));
    expect(title()).toBe("Maior classe em 12 meses: Fundos Imobiliários, com R$ 6 mil");
    expect(legendItems()).toEqual(["Fundos Imobiliários", "Renda Fixa", "Ações Nacionais", "Retiradas"]);
    expect(screen.queryByRole("combobox", { name: "Comparar com" })).toBeNull();
    // Fora de Todas, não há o agrupar por carteira.
    expect(screen.queryByRole("button", { name: "Carteira" })).toBeNull();
    // O balão do mês agrupado diz cada classe com compra, a retirada e o líquido.
    fireEvent.focus(screen.getByRole("slider", { name: "Percorrer os meses do gráfico" }));
    fireEvent.change(screen.getByRole("slider", { name: "Percorrer os meses do gráfico" }), { target: { value: "2" } });
    const balloon = read(tooltip(container));
    expect(balloon).toContain("fev/2026");
    expect(balloon).toMatch(/Fundos ImobiliáriosR\$ 2\.000,00/);
    expect(balloon).toMatch(/Ações NacionaisR\$ 1\.000,00/);
    expect(balloon).not.toContain("Renda Fixa");
    expect(balloon).toContain("Retiradas−R$ 500,00");
    expect(balloon).toMatch(/LíquidoR\$ 2\.500,00/);
  });

  it("em Todas, agrupar por carteira dá o nome e a cor de cada uma; fora de Todas, volta ao total", async () => {
    const { user, rerender } = show(overview(), PORTFOLIOS);
    await user.click(screen.getByRole("button", { name: "Carteira" }));
    expect(title()).toBe("Maior carteira em 12 meses: Minha carteira, com R$ 6 mil");
    expect(legendItems()).toEqual(["Minha carteira", "Reserva", "Retiradas"]);
    rerender(<RhythmPanel overview={overview()} portfolios={null} />);
    expect(title()).toBe("Você aportou em 4 dos 12 meses; o maior foi fev/2026, com R$ 3 mil");
    expect(screen.getByRole("button", { name: "Total" })).toHaveAttribute("aria-pressed", "true");
  });

  it("Comparar com Nenhum tira a linha; o objetivo escolhido que some volta à média", async () => {
    const withObjective = overview({ references: [objectiveReference("o-1", 2_500)] });
    const { user, rerender } = show(withObjective);
    const compare = screen.getByRole("combobox", { name: "Comparar com" });
    await user.selectOptions(compare, "Nenhum");
    expect(legend()).not.toContain("Média do período");
    expect(title()).toBe("Você aportou em 4 dos 12 meses; o maior foi fev/2026, com R$ 3 mil");

    await user.selectOptions(compare, "O que Patrimônio total pede");
    // Só fevereiro (fechado) chegou aos R$ 2,5 mil; novembro também, mas ainda não fechou.
    expect(title()).toBe("1 dos 11 meses fechados chegaram aos R$ 2,5 mil por mês que Patrimônio total pede");
    expect(legendItems()).toEqual(["Compras", "Chegou ao valor do objetivo", "Retiradas", "Líquido do mês", "O que Patrimônio total pede por mês"]);

    // O objetivo saiu das referências (apagado, ou atingido): a comparação volta à média do período.
    rerender(<RhythmPanel overview={overview()} portfolios={null} />);
    expect(screen.getByRole("combobox", { name: "Comparar com" })).toHaveDisplayValue("Média do período");
    expect(legendItems()).toContain("Média do período");
  });

  it("o objetivo informado entra com o nome dele na legenda", async () => {
    const informed = overview({ references: [objectiveReference("o-2", 1_000, { kind: "objective_informed", deadline: null })] });
    const { user } = show(informed);
    await user.selectOptions(screen.getByRole("combobox", { name: "Comparar com" }), "O informado em Patrimônio total");
    expect(legendItems()).toContain("O aporte por mês informado em Patrimônio total");
    expect(title()).toBe("3 dos 11 meses fechados chegaram aos R$ 1 mil por mês que você informou em Patrimônio total");
  });

  it("com o olho fechado, o título não traz valor e a linha não escreve o número", () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    const { container } = show();
    expect(title()).toBe("Você aportou em 4 dos 12 meses");
    expect(read(container.querySelector(".contrib-plot__reference"))).toBe("Média do período");
    expect(container.querySelector(".contrib-plot__value")).toBeNull();
  });
});

describe("Mês a mês: o gráfico pelo teclado e pelo ponteiro", () => {
  it("o controle deslizante diz o mês, e o balão segue; Esc fecha", async () => {
    const { user, container } = show();
    const slider = screen.getByRole("slider", { name: "Percorrer os meses do gráfico" });
    expect(tooltip(container)).toBeNull();
    // O foco abre no mês mais novo.
    fireEvent.focus(slider);
    expect(read(tooltip(container))).toContain("nov/2026 (até 25/11)");
    fireEvent.change(slider, { target: { value: "2" } });
    expect(slider.getAttribute("aria-valuetext")?.replaceAll("\u00a0", " ")).toBe(
      "fev/2026: compras R$ 3.000,00, retiradas R$ 500,00, líquido R$ 2.500,00, 1 aporte",
    );
    const balloon = read(tooltip(container));
    expect(balloon).toMatch(/ComprasR\$ 3\.000,00/);
    expect(balloon).toMatch(/Aportes1$/);
    // Um mês sem retirada não fala de retirada.
    fireEvent.change(slider, { target: { value: "5" } });
    expect(slider.getAttribute("aria-valuetext")?.replaceAll("\u00a0", " ")).toBe("mai/2026: compras R$ 2.000,00, 1 aporte");
    await user.click(slider);
    await user.keyboard("{Escape}");
    expect(slider).not.toHaveFocus();
    expect(tooltip(container)).toBeNull();
  });

  it("o ponteiro aponta o mês pela posição; ao sair, o mouse fecha o balão e o toque o mantém", () => {
    const { container } = show();
    const plot = container.querySelector(".contrib-plot") as HTMLElement;
    vi.spyOn(plot, "getBoundingClientRect").mockReturnValue({ left: 0, top: 0, width: 1_200, height: 232, right: 1_200, bottom: 232, x: 0, y: 0, toJSON: () => ({}) });
    // 12 meses em 1.200 px: o terceiro mês (fev/2026) vai de 200 a 300.
    fireEvent.pointerMove(plot, { clientX: 250 });
    expect(read(tooltip(container))).toContain("fev/2026");
    fireEvent.pointerLeave(plot, { pointerType: "mouse" });
    expect(tooltip(container)).toBeNull();
    // Além da borda, o último mês.
    fireEvent.pointerDown(plot, { clientX: 5_000, pointerType: "touch" });
    expect(read(tooltip(container))).toContain("nov/2026 (até 25/11)");
    fireEvent.pointerLeave(plot, { pointerType: "touch" });
    expect(read(tooltip(container))).toContain("nov/2026 (até 25/11)");
  });

  it("o desenho sem medida não aponta nada", () => {
    const { container } = show();
    const plot = container.querySelector(".contrib-plot") as HTMLElement;
    vi.spyOn(plot, "getBoundingClientRect").mockReturnValue({ left: 0, top: 0, width: 0, height: 0, right: 0, bottom: 0, x: 0, y: 0, toJSON: () => ({}) });
    fireEvent.pointerMove(plot, { clientX: 250 });
    expect(tooltip(container)).toBeNull();
  });
});

describe("Mês a mês: Acumulado e 12 meses móveis", () => {
  it("Acumulado: o título soma compras e líquido; a escolha fica lembrada e o Recorte some", async () => {
    const { user } = show();
    await user.click(screen.getByRole("button", { name: "Acumulado" }));
    expect(title()).toBe("Em 12 meses, as compras somaram R$ 9 mil; descontadas as retiradas, R$ 8,5 mil");
    expect(screen.getByRole("img", { name: named(`${title()}. Aportado e líquido acumulados mês a mês, em 12 meses.`) })).toBeInTheDocument();
    expect(window.localStorage.getItem(`${VIEW_CHOICE_PREFIX}aportes.mes-a-mes`)).toBe("accumulated");
    expect(screen.queryByRole("button", { name: "Ano" })).toBeNull();
    expect(screen.queryByRole("list", { name: "Legenda" })).toBeNull();
  });

  it("12 meses móveis: do começo ao fim do período, com o seu número comparando o ano anterior", async () => {
    const rolling = [
      { month: "2025-11", bought: 7_000, net: 7_000 },
      { month: "2025-12", bought: 7_500, net: 7_500 },
      { month: "2026-11", bought: 9_000, net: 8_500 },
    ];
    const { user } = show(overview({ rolling_12m: rolling }));
    await user.click(screen.getByRole("button", { name: "12 meses móveis" }));
    expect(title()).toBe("O aportado em 12 meses foi de R$ 7,5 mil (dez/2025) para R$ 9 mil (nov/2026)");
    expect(screen.getByRole("region", { name: named(title()) })).toHaveAccessibleDescription(
      "O aportado nos 12 meses que terminam em cada mês; usa o livro inteiro, para trás do período",
    );
    expect(screen.getByRole("img", { name: /O aportado nos 12 meses até cada mês\.$/ })).toBeInTheDocument();
    expect(read(screen.getByText(/^Nos 12 meses até nov\/2026 você aportou/))).toBe("Nos 12 meses até nov/2026 você aportou R$ 9.000,00; nos 12 meses até nov/2025, R$ 7.000,00.");
  });

  it("12 meses móveis antes do primeiro ano de compras: diz a partir de quando a soma aparece", () => {
    window.localStorage.setItem(`${VIEW_CHOICE_PREFIX}aportes.mes-a-mes`, "rolling");
    const young = overview({ rolling_12m: [], history: [historyMonth("2026-03", 1_000), historyMonth("2026-04", 500)] });
    const { rerender } = show(young);
    expect(screen.getByText("A soma de 12 meses aparece quando o livro completa o primeiro ano de compras (a partir de fev/2027).")).toBeInTheDocument();
    expect(title()).toBe("Aportado em 12 meses, mês a mês");
    // A virada do ano: um livro que começa em dezembro fecha o primeiro ano em novembro.
    rerender(<RhythmPanel overview={overview({ rolling_12m: [], history: [historyMonth("2025-12", 1_000)] })} portfolios={null} />);
    expect(screen.getByText(/\(a partir de nov\/2026\)\.$/)).toBeInTheDocument();
    rerender(<RhythmPanel overview={overview({ rolling_12m: [], history: [] })} portfolios={null} />);
    expect(screen.getByText("A soma de 12 meses aparece quando o livro completa o primeiro ano de compras.")).toBeInTheDocument();
  });

  it("sem aporte no período: um aviso no lugar do gráfico, em qualquer visão", () => {
    const base = sampleOverview();
    show(sampleOverview({ months: [overviewMonth("2026-11", 0)], totals: { ...base.totals, contributions: 0, bought: 0, withdrawn: 0, net: 0 } }));
    expect(screen.getByText("Nenhum aporte nesse período.")).toBeInTheDocument();
    expect(screen.queryByRole("slider")).toBeNull();
    expect(title()).toBe("Nenhum aporte em 12 meses");
  });
});
