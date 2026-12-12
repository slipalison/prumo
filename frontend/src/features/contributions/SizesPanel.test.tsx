import { fireEvent, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { ContributionPoint, ContributionsOverview } from "../../api/contributionsTypes";
import { HIDE_VALUES_KEY } from "../../lib/privacy";
import { VIEW_CHOICE_PREFIX } from "../../lib/viewChoice";
import { point, sampleOverview } from "../../test/contributionsOverview";
import { renderWithProviders } from "../../test/render";
import { SizesPanel } from "./SizesPanel";

/*
 * Tamanho dos aportes de Carteira › Aportes, sozinho: Faixas de valor e Cada
 * aporte, o "seu número", os poucos aportes e o gráfico pelo teclado e pelo
 * ponteiro. FICTÍCIO.
 */

const read = (element: Element | null) => (element?.textContent ?? "").replaceAll("\u00a0", " ");
const flat = (text: string | null | undefined) => (text ?? "").replaceAll("\u00a0", " ");

const NAMES: Record<string, string> = { "p-1": "Minha carteira", "p-2": "Reserva" };

/** Seis aportes: de R$ 1.000 a R$ 3.000; dois de R$ 1.500 no mesmo dia, um em cada carteira. Média R$ 1.700, mediana R$ 1.500. */
const SIX: ContributionPoint[] = [
  point("2025-12-10", 1_000),
  point("2026-02-10", 1_500, "p-1"),
  point("2026-02-10", 1_500, "p-2"),
  point("2026-05-12", 2_000),
  point("2026-09-08", 1_200, "p-2"),
  point("2026-11-10", 3_000),
];

function overview(points: ContributionPoint[], mean: number | null, median: number | null): ContributionsOverview {
  const base = sampleOverview();
  return sampleOverview({ points, totals: { ...base.totals, contributions: points.length, mean, median } });
}

function show(data: ContributionsOverview = overview(SIX, 1_700, 1_500), portfolioName: ((id: string) => string | null) | null = null) {
  return renderWithProviders(<SizesPanel overview={data} portfolioName={portfolioName} />);
}

const title = () => read(screen.getByRole("heading", { level: 2 }));
const tooltip = (container: HTMLElement) => container.querySelector(".chart__tooltip");
const box = (width: number) => ({ left: 0, top: 0, width, height: 200, right: width, bottom: 200, x: 0, y: 0, toJSON: () => ({}) });

afterEach(() => vi.restoreAllMocks());

describe("Tamanho dos aportes: Faixas de valor", () => {
  it("o título diz a faixa mais cheia; a tabela traz cada faixa, a média e a mediana; o seu número explica a diferença", () => {
    show();
    const table = screen.getByRole("table", { name: "Aportes por faixa de valor" });
    const rows = within(table)
      .getAllByRole("row")
      .slice(1)
      .map((row) => [read(within(row).getByRole("rowheader")), read(within(row).getByRole("cell"))]);
    // Do zero ao maior aporte, em passos redondos; o de R$ 1.000 abre a faixa dele, o de R$ 3.000 fecha a última.
    expect(rows).toEqual([
      ["de R$ 0 a R$ 500", "0"],
      ["de R$ 500 a R$ 1 mil", "0"],
      ["de R$ 1 mil a R$ 1,5 mil", "2"],
      ["de R$ 1,5 mil a R$ 2 mil", "2"],
      ["de R$ 2 mil a R$ 2,5 mil", "1"],
      ["de R$ 2,5 mil a R$ 3 mil", "1"],
    ]);
    // No empate, a primeira das mais cheias.
    expect(title()).toBe("2 dos 6 aportes ficaram entre R$ 1 mil e R$ 1,5 mil");
    expect(screen.getByText("Mediana: R$ 1.500,00.", { normalizer: flat })).toBeInTheDocument();
    expect(screen.getByText("Média: R$ 1.700,00.", { normalizer: flat })).toBeInTheDocument();
    expect(screen.getByText("Metade dos seus aportes foi de até R$ 1.500,00; a média, R$ 1.700,00, fica acima: os aportes maiores puxam a média.", { normalizer: flat })).toBeInTheDocument();
  });

  it("pelo teclado: o foco abre na faixa do maior aporte, a seta anda, Esc fecha", async () => {
    const { user, container } = show();
    const slider = screen.getByRole("slider", { name: "Percorrer as faixas de valor" });
    fireEvent.focus(slider);
    expect(flat(slider.getAttribute("aria-valuetext"))).toMatch(/: 1 aporte$/);
    expect(read(tooltip(container))).toMatch(/^De R\$ .* a R\$ 3 milAportes1$/);
    fireEvent.change(slider, { target: { value: "0" } });
    expect(flat(slider.getAttribute("aria-valuetext"))).toMatch(/^de R\$ 0 a R\$ [\d.,]+( mil)?: 0 aportes$/);
    await user.click(slider);
    await user.keyboard("{Escape}");
    expect(tooltip(container)).toBeNull();
  });

  it("pelo ponteiro: a faixa pela posição", () => {
    const { container } = show();
    const plot = container.querySelector(".contrib-plot") as HTMLElement;
    vi.spyOn(plot, "getBoundingClientRect").mockReturnValue(box(600));
    fireEvent.pointerMove(plot, { clientX: 0 });
    expect(read(tooltip(container))).toMatch(/^De R\$ 0 a /);
    fireEvent.pointerMove(plot, { clientX: 599 });
    expect(read(tooltip(container))).toMatch(/a R\$ 3 milAportes1$/);
  });

  it("com poucos aportes as faixas não dizem muito: o aviso fala de um ou de vários", () => {
    const { rerender } = show(overview([point("2026-05-12", 2_000)], 2_000, 2_000));
    expect(screen.getByText("Com 1 aporte no período, as faixas não dizem muito: ele está na lista abaixo.")).toBeInTheDocument();
    expect(title()).toBe("Tamanho dos aportes em 12 meses");
    expect(screen.queryByRole("slider")).toBeNull();
    rerender(<SizesPanel overview={overview(SIX.slice(0, 3), 1_333.33, 1_500)} portfolioName={null} />);
    expect(screen.getByText("Com 3 aportes no período, as faixas não dizem muito: eles estão na lista abaixo.")).toBeInTheDocument();
  });

  it("sem aporte: o aviso, sem gráfico nem o seu número", () => {
    show(overview([], null, null));
    expect(screen.getByText("Nenhum aporte nesse período.")).toBeInTheDocument();
    expect(screen.queryByRole("slider")).toBeNull();
    expect(screen.queryByText(/Metade dos seus aportes/)).toBeNull();
  });

  it("com o olho fechado: o título e o seu número sem valor", () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    show();
    expect(title()).toBe("Tamanho dos aportes em 12 meses");
    expect(screen.getByText("A média fica 13% acima da mediana: poucos aportes grandes puxam a média.")).toBeInTheDocument();
    expect(screen.getByRole("region", { name: "Tamanho dos aportes em 12 meses" }).textContent).not.toMatch(/R\$\s*\d/);
  });
});

describe("Tamanho dos aportes: Cada aporte", () => {
  it("um ponto por aporte no tempo; em Todas, a carteira na tabela, no balão e no controle", async () => {
    const { user, container } = show(overview(SIX, 1_700, 1_500), (id) => NAMES[id] ?? null);
    await user.click(screen.getByRole("button", { name: "Cada aporte" }));
    expect(title()).toBe("Os aportes foram de R$ 1 mil a R$ 3 mil em 12 meses");
    expect(window.localStorage.getItem(`${VIEW_CHOICE_PREFIX}aportes.tamanho`)).toBe("points");
    const table = screen.getByRole("table", { name: "Cada aporte, em 12 meses" });
    expect(within(table).getAllByRole("columnheader").map((th) => read(th))).toEqual(["Data", "Carteira", "Valor"]);
    // Na ordem do tempo, os dois de 10/02 um em cada carteira.
    expect(within(table).getAllByRole("rowheader").map((th) => read(th))).toEqual(["10/12/2025", "10/02/2026", "10/02/2026", "12/05/2026", "08/09/2026", "10/11/2026"]);
    expect(container.querySelectorAll(".contrib-plot__dot")).toHaveLength(6);

    const slider = screen.getByRole("slider", { name: "Percorrer os aportes do gráfico" });
    fireEvent.focus(slider);
    expect(flat(slider.getAttribute("aria-valuetext"))).toBe("10/11/2026, Minha carteira, R$ 3.000,00");
    fireEvent.change(slider, { target: { value: "4" } });
    expect(flat(slider.getAttribute("aria-valuetext"))).toBe("08/09/2026, Reserva, R$ 1.200,00");
    expect(read(tooltip(container))).toBe("08/09/2026CarteiraReservaAporteR$ 1.200,00");
  });

  it("o ponteiro anda pelo tempo: aponta o aporte do dia mais perto", () => {
    window.localStorage.setItem(`${VIEW_CHOICE_PREFIX}aportes.tamanho`, "points");
    const { container } = show();
    const plot = container.querySelector(".contrib-plot") as HTMLElement;
    vi.spyOn(plot, "getBoundingClientRect").mockReturnValue(box(335));
    // De 10/12/2025 a 10/11/2026 são 335 dias: 1 px por dia. 150 px é 09/05/2026, a 3 dias do aporte de 12/05.
    fireEvent.pointerMove(plot, { clientX: 150 });
    expect(read(tooltip(container))).toBe("12/05/2026AporteR$ 2.000,00");
    // Fora de Todas, o balão não fala de carteira.
    expect(read(tooltip(container))).not.toContain("Carteira");
  });

  it("um aporte só fica no meio do desenho, com a média tracejada", () => {
    window.localStorage.setItem(`${VIEW_CHOICE_PREFIX}aportes.tamanho`, "points");
    const { container } = show(overview([point("2026-05-12", 2_000)], 2_000, 2_000));
    const dots = container.querySelectorAll(".contrib-plot__dot");
    expect(dots).toHaveLength(1);
    const svg = container.querySelector(".contrib-plot__svg") as SVGSVGElement;
    const width = Number(svg.getAttribute("viewBox")?.split(" ")[2]);
    // Entre o eixo (52 px) e a borda direita (12 px), no meio.
    expect(Number(dots[0]?.getAttribute("cx"))).toBeCloseTo(52 + (width - 52 - 12) / 2);
    expect(read(container.querySelector(".contrib-plot__reference"))).toBe("média");
    expect(title()).toBe("Os aportes foram de R$ 2 mil a R$ 2 mil em 12 meses");
  });

  it("com o olho fechado: o nome do gráfico no título e nenhum valor", () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    window.localStorage.setItem(`${VIEW_CHOICE_PREFIX}aportes.tamanho`, "points");
    show();
    expect(title()).toBe("Cada aporte em 12 meses");
    expect(screen.getByRole("region", { name: "Cada aporte em 12 meses" }).textContent).not.toMatch(/R\$\s*\d/);
  });
});
