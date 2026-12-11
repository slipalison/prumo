import { screen, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { renderApp } from "../../test/render";

/*
 * Ordenar as Referências de preço (docs/design.md, "Ordenar tabelas e
 * listas"): Ações e FIIs com ordem própria, abrindo na ordem da Carteira
 * (caso B). A linha aberta do FII viaja com a linha.
 */

async function openFunds() {
  const rendered = renderApp("analise/referencias");
  const references = await screen.findByRole("region", { name: "Referências de preço" });
  const funds = within(references).getByRole("table", { name: /^FIIs/ });
  return { ...rendered, references, funds };
}

const fundNames = (table: HTMLElement) =>
  within(table)
    .getAllByRole("rowheader")
    .map((cell) => /[A-Z]{4}11/.exec(cell.textContent ?? "")?.[0]);

describe("Ordenar: Referências de preço", () => {
  it("abre na ordem da Carteira, sem coluna ativa; VP ordena do maior e Rendimento põe o sem valor no fim", async () => {
    const { user, references, funds } = await openFunds();
    expect(fundNames(funds)).toEqual(["KNRI11", "HGLG11", "MXRF11", "HIBR11", "FOFF11", "TRXF11"]);
    expect(funds.querySelectorAll("th[aria-sort]")).toHaveLength(0);
    expect(within(references).getByRole("combobox", { name: "Ordenar por" })).toBeInTheDocument();
    await user.click(within(funds).getByRole("button", { name: "Ordenar por VP" }));
    expect(fundNames(funds)).toEqual(["HGLG11", "TRXF11", "KNRI11", "HIBR11", "FOFF11", "MXRF11"]);
    expect(within(funds).getByRole("columnheader", { name: /^VP/ })).toHaveAttribute("aria-sort", "descending");
    expect(localStorage.getItem("prumo.sort.v1.analise.referencias.fiis")).toBe('{"by":"nav","dir":"desc"}');
    // Sem tipo, sem Rendimento: no fim nos dois sentidos.
    await user.click(within(funds).getByRole("button", { name: "Rendimento" }));
    expect(fundNames(funds).at(-1)).toBe("TRXF11");
    await user.click(within(funds).getByRole("button", { name: "Rendimento" }));
    expect(fundNames(funds).at(-1)).toBe("TRXF11");
    // As Ações guardam a ordem delas à parte.
    expect(localStorage.getItem("prumo.sort.v1.analise.referencias.acoes")).toBeNull();
  });

  it("a linha aberta do FII vai junto com ele quando a ordem muda", async () => {
    const { user, funds } = await openFunds();
    const toggle = within(funds).getByRole("button", { name: "KNRI11: caixa, liquidez e crescimento" });
    await user.click(toggle);
    expect(toggle).toHaveAttribute("aria-expanded", "true");
    await user.click(within(funds).getByRole("button", { name: "Ordenar por FII" }));
    expect(fundNames(funds)).toEqual(["FOFF11", "HGLG11", "HIBR11", "KNRI11", "MXRF11", "TRXF11"]);
    const row = within(funds).getByRole("rowheader", { name: /^KNRI11/ }).closest("tr") as HTMLElement;
    expect(row.nextElementSibling).toHaveAttribute("id", "references-detail-a-knri");
    expect(within(funds).getByRole("button", { name: "KNRI11: caixa, liquidez e crescimento" })).toHaveAttribute("aria-expanded", "true");
  });
});
