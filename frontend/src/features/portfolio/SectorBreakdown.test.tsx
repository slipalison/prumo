import { screen, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { renderApp } from "../../test/render";
import { getDb } from "../../test/server";

async function openPortfolio() {
  const rendered = renderApp("carteira/composicao");
  await screen.findByRole("heading", { name: "Do que a carteira é feita?" });
  return rendered;
}

/* Setor e tipo de fundo moram em Carteira › Composição, um painel por classe, abertos também no celular. */
describe("Setor e tipo de fundo na Composição", () => {
  it("FIIs por tipo: o título conta o maior, as barras vêm ordenadas e o maior é o destaque", async () => {
    await openPortfolio();
    const breakdown = screen.getByRole("region", { name: "Tijolo é 70,3% dos Fundos Imobiliários" });
    expect(breakdown).toHaveTextContent("Parte de cada tipo de fundo no valor dos Fundos Imobiliários");
    const bars = within(breakdown).getByRole("list", { name: "Por tipo de fundo em Fundos Imobiliários" });
    const rows = within(bars).getAllByRole("listitem");
    expect(rows.map((li) => li.textContent)).toEqual(["Tijolo70,3%", "Papel13,0%", "Sem setor16,7%"]);
    expect(rows[0]).toHaveClass("is-focus");
    expect(rows[2]).not.toHaveClass("is-focus");
    expect(within(breakdown).getByRole("button", { name: "Barras", pressed: true })).toBeInTheDocument();
  });

  it("a rosca é a outra visão, com a lista escrita, e a escolha fica lembrada", async () => {
    const { user, unmount } = await openPortfolio();
    const breakdown = screen.getByRole("region", { name: "Tijolo é 70,3% dos Fundos Imobiliários" });
    await user.click(within(breakdown).getByRole("button", { name: "Rosca" }));
    expect(within(breakdown).getByRole("img", { name: /Por tipo de fundo em Fundos Imobiliários: Tijolo 70,3%/ })).toBeInTheDocument();
    expect(within(breakdown).getAllByRole("listitem").map((li) => li.textContent)).toEqual(["Tijolo70,3%", "Papel13,0%", "Sem setor16,7%"]);
    unmount();

    await openPortfolio();
    const again = screen.getByRole("region", { name: "Tijolo é 70,3% dos Fundos Imobiliários" });
    expect(within(again).getByRole("button", { name: "Rosca", pressed: true })).toBeInTheDocument();
  });

  it("um setor só vira frase, sem desenho e sem escolha de visão", async () => {
    await openPortfolio();
    const breakdown = screen.getByRole("region", { name: "Financeiro é 100,0% das Ações Nacionais" });
    expect(within(breakdown).queryByRole("img")).not.toBeInTheDocument();
    expect(within(breakdown).queryByRole("list")).not.toBeInTheDocument();
    expect(within(breakdown).queryByRole("button", { name: "Rosca" })).not.toBeInTheDocument();
  });

  it("só aparece onde há fonte de setor", async () => {
    await openPortfolio();
    expect(screen.getAllByRole("heading", { name: / é \d+,\d% d(as|os) / })).toHaveLength(2);
    for (const name of ["Criptomoedas", "Renda Fixa", "Ações Internacionais"]) {
      expect(screen.queryByRole("region", { name: new RegExp(`% de ${name}$`) })).not.toBeInTheDocument();
    }
  });

  it("diz que o setor está indisponível quando a fonte ainda não respondeu", async () => {
    for (const asset of getDb().assets) {
      delete asset.sector;
      delete asset.subsector;
      delete asset.segment;
    }
    await openPortfolio();
    const stocks = screen.getByRole("region", { name: "Por setor em Ações Nacionais" });
    expect(within(stocks).getByText(/Setor indisponível por enquanto: a B3 ainda não respondeu/)).toBeInTheDocument();
    const fiis = screen.getByRole("region", { name: "Por tipo de fundo em Fundos Imobiliários" });
    expect(within(fiis).getByText(/Setor indisponível por enquanto: a CVM ainda não respondeu/)).toBeInTheDocument();
    expect(within(fiis).queryByRole("img")).not.toBeInTheDocument();
  });
});
