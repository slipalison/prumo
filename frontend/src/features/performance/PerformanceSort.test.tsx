import { screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { describe, expect, it } from "vitest";
import { HIDE_VALUES_KEY } from "../../lib/privacy";
import { sampleAttribution, sampleClasses, sampleNetWorth, samplePerformance } from "../../test/performanceHandlers";
import { renderApp } from "../../test/render";
import { server } from "../../test/server";

/*
 * Ordenar as tabelas do Desempenho (docs/design.md, "Ordenar tabelas e
 * listas"): Contribuição de cada ativo, Por classe e Ano a ano. Dados
 * FICTÍCIOS de test/performanceHandlers.
 */

function serve() {
  server.use(
    http.get("/api/v1/history/net-worth", () => HttpResponse.json(sampleNetWorth())),
    http.get("/api/v1/performance", () => HttpResponse.json(samplePerformance())),
    http.get("/api/v1/performance/classes", () => HttpResponse.json(sampleClasses())),
    http.get("/api/v1/performance/attribution", () => HttpResponse.json(sampleAttribution())),
  );
}

async function open() {
  serve();
  const rendered = renderApp("desempenho");
  await screen.findByRole("heading", { name: "Você está ganhando do CDI?" });
  return rendered;
}

/** O rótulo de cada linha do corpo (o cabeçalho de linha). */
const rowHeads = (table: HTMLElement) =>
  within(table)
    .getAllByRole("rowheader")
    .map((cell) => cell.textContent ?? "");

describe("Desempenho: ordenar as tabelas", () => {
  it("Contribuição de cada ativo: abre pela contribuição; a rentabilidade sem número fica no fim nos dois sentidos", async () => {
    const { user } = await open();
    const card = (await screen.findByRole("group", { name: "Visão da contribuição" })).closest("section") as HTMLElement;
    await user.click(within(card).getByRole("button", { name: "Por ativo" }));
    const table = await within(card).findByRole("table", { name: /^Contribuição, peso médio e rentabilidade de cada ativo/ });
    expect(table.querySelector("caption")).toHaveTextContent("Ordenada por Contribuição, maior primeiro. Os cabeçalhos com botão ordenam.");
    expect(rowHeads(table)[0]).toMatch(/^KNRI11/);
    expect(rowHeads(table)[1]).toMatch(/^HGLG11/);
    expect(rowHeads(table)[2]).toMatch(/^BTC/);

    await user.click(within(table).getByRole("button", { name: "Rentabilidade" }));
    expect(rowHeads(table)[0]).toMatch(/^KNRI11/);
    expect(rowHeads(table)[2]).toMatch(/^HGLG11/);
    expect(window.localStorage.getItem("prumo.sort.v1.desempenho.atribuicao.ativos")).toBe('{"by":"return","dir":"desc"}');
    await user.click(within(table).getByRole("button", { name: "Rentabilidade" }));
    expect(rowHeads(table)[0]).toMatch(/^BTC/);
    expect(rowHeads(table)[2]).toMatch(/^HGLG11/);
    // A ordem padrão é uma opção com nome: voltar por ela apaga a escolha.
    await user.selectOptions(within(card).getByRole("combobox", { name: "Ordenar por" }), "Contribuição (padrão)");
    expect(rowHeads(table)[0]).toMatch(/^KNRI11/);
    expect(window.localStorage.getItem("prumo.sort.v1.desempenho.atribuicao.ativos")).toBeNull();
  });

  it("Por classe: abre pelo peso; a classe ordena na ordem das classes, e o foco fica no botão clicado", async () => {
    const { user } = await open();
    const panel = await screen.findByRole("region", { name: /^1 de 2 classes rendeu acima do índice dela/ });
    const table = await within(panel).findByRole("table");
    expect(rowHeads(table)[0]).toMatch(/^Fundos Imobiliários/);
    await user.click(within(table).getByRole("button", { name: "Rentabilidade" }));
    expect(within(table).getByRole("button", { name: "Rentabilidade" })).toHaveFocus();
    expect(within(table).getByRole("button", { name: "Rentabilidade" }).closest("th")).toHaveAttribute("aria-sort", "descending");
    await user.click(within(table).getByRole("button", { name: "Rentabilidade" }));
    expect(rowHeads(table)[0]).toMatch(/^Cripto/);
    // Contra o índice: o FII ganhou do IFIX, a cripto perdeu do bitcoin.
    await user.click(within(table).getByRole("button", { name: "Contra o índice" }));
    expect(rowHeads(table)[0]).not.toMatch(/^Cripto/);
    expect(within(panel).getByRole("combobox", { name: "Ordenar por" })).toHaveValue("versus");
    expect(screen.getByText("Ordenado por Contra o índice, maior primeiro.")).toBeInTheDocument();
  });

  it("Ano a ano: o ano e a linha do índice dele andam juntos em qualquer ordem", async () => {
    const { user } = await open();
    const panel = await screen.findByRole("region", { name: /^A carteira ficou acima do CDI/ });
    await user.selectOptions(within(panel).getByRole("combobox", { name: "Comparar com" }), "ifix");
    const table = within(panel).getByRole("table");
    expect(table.querySelector("caption")).toHaveTextContent("Ordenada por Ano, do mais novo ao mais velho. Os cabeçalhos com botão ordenam.");
    expect(rowHeads(table)).toEqual(["2026", "2026, IFIX", "2025", "2025, IFIX"]);

    await user.click(within(table).getByRole("button", { name: "Ano" }));
    expect(rowHeads(table)).toEqual(["2025", "2025, IFIX", "2026", "2026, IFIX"]);
    expect(within(table).getByRole("button", { name: "Ano" }).closest("th")).toHaveAttribute("aria-sort", "ascending");
    expect(window.localStorage.getItem("prumo.sort.v1.desempenho.ano-a-ano")).toBe('{"by":"year","dir":"asc"}');
    // Clicar de novo volta ao sentido padrão do Ano: a escolha some.
    await user.click(within(table).getByRole("button", { name: "Ano" }));
    expect(rowHeads(table)).toEqual(["2026", "2026, IFIX", "2025", "2025, IFIX"]);
    expect(window.localStorage.getItem("prumo.sort.v1.desempenho.ano-a-ano")).toBeNull();

    // Pela rentabilidade do ano, do menor: 2025 (+0,50%) antes de 2026 (+1,99%); o índice segue o ano.
    await user.click(within(table).getByRole("button", { name: "No ano" }));
    await user.click(within(table).getByRole("button", { name: "No ano" }));
    expect(rowHeads(table)).toEqual(["2025", "2025, IFIX", "2026", "2026, IFIX"]);
    expect(within(panel).getByRole("button", { name: "Sentido: Menor primeiro" })).toBeInTheDocument();
  });

  it("nenhuma frase de ordem diz melhor ou pior, e com o olho fechado nenhuma opção mostra R$", async () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    const { user } = await open();
    const card = (await screen.findByRole("group", { name: "Visão da contribuição" })).closest("section") as HTMLElement;
    await user.click(within(card).getByRole("button", { name: "Por ativo" }));
    await within(card).findByRole("table");
    await waitFor(() => expect(screen.getAllByRole("combobox", { name: "Ordenar por" }).length).toBeGreaterThanOrEqual(3));
    for (const bar of document.querySelectorAll(".sort-bar")) {
      expect(bar.textContent).not.toMatch(/melhor|pior|R\$/i);
    }
  });
});
