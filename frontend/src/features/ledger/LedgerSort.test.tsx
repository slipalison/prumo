import { screen, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { Transaction } from "../../api/ledgerTypes";
import { renderApp } from "../../test/render";
import { getDb, server } from "../../test/server";

/*
 * Ordenar os lançamentos do ativo (docs/design.md, "Ordenar tabelas e
 * listas"): no navegador, sem pedir nada ao servidor (a rota não muda).
 * Dados FICTÍCIOS do livro de teste.
 */

const STORAGE_ID = "prumo.sort.v1.ativo.lancamentos";

async function openKnri() {
  const paths: URL[] = [];
  server.events.on("request:start", ({ request }) => {
    const url = new URL(request.url);
    if (request.method === "GET" && url.pathname.endsWith("/transactions")) paths.push(url);
  });
  const rendered = renderApp("carteira");
  await screen.findByRole("heading", { name: "A carteira está na meta?" });
  await rendered.user.click(screen.getByRole("button", { name: /KNRI11/ }));
  const dialog = await screen.findByRole("dialog", { name: "KNRI11" });
  await rendered.user.click(within(dialog).getByRole("tab", { name: "Lançamentos" }));
  const ledger = within(dialog).getByRole("region", { name: "Lançamentos" });
  await within(ledger).findByText("8 cotas × R$ 125,00");
  return { ...rendered, ledger, paths };
}

const dates = (ledger: HTMLElement) =>
  within(ledger)
    .getAllByRole("listitem")
    .map((item) => item.textContent?.match(/\d{2}\/\d{2}\/\d{4}/)?.[0]);

describe("Lançamentos: ordenar", () => {
  it("abre do mais recente; inverter e voltar apaga a escolha, e o servidor nunca recebe sort", async () => {
    const { user, ledger, paths } = await openKnri();
    expect(dates(ledger)).toEqual(["10/02/2026", "03/03/2025"]);
    const select = within(ledger).getByRole("combobox", { name: "Ordenar por" });
    expect(within(select).getByRole("option", { name: "Data (padrão)" })).toBeInTheDocument();
    expect(within(select).getByRole("option", { name: "Quantidade" })).toBeInTheDocument();

    await user.click(within(ledger).getByRole("button", { name: /^Sentido:/ }));
    expect(dates(ledger)).toEqual(["03/03/2025", "10/02/2026"]);
    expect(window.localStorage.getItem(STORAGE_ID)).toBe('{"by":"trade_date","dir":"asc"}');
    await user.click(within(ledger).getByRole("button", { name: /^Sentido:/ }));
    expect(dates(ledger)).toEqual(["10/02/2026", "03/03/2025"]);
    expect(window.localStorage.getItem(STORAGE_ID)).toBeNull();

    await user.selectOptions(select, "Quantidade");
    expect(window.localStorage.getItem(STORAGE_ID)).toBe('{"by":"quantity","dir":"desc"}');
    await user.selectOptions(select, "Data (padrão)");
    expect(window.localStorage.getItem(STORAGE_ID)).toBeNull();

    expect(paths.length).toBeGreaterThan(0);
    expect(paths.every((url) => !url.searchParams.has("sort") && !url.searchParams.has("direction"))).toBe(true);
  });

  it("renda fixa por valor: Valor ordena pelo valor que a linha escreve, e a amortização escreve zero", async () => {
    const base = {
      asset_id: "a-ipca",
      asset_class: "fixed_income",
      symbol: null,
      display_name: "Tesouro IPCA+ 2035",
      unit_price: 1,
      fees: 0,
      currency: "BRL",
      fx_rate: null,
      source: "manual",
      external_ref: null,
      contribution_id: null,
      created_at: "2026-01-01T12:00:00Z",
    } as const;
    const book: Transaction[] = [
      { ...base, id: "t-ipca-1", kind: "opening", trade_date: "2025-01-10", quantity: 85000 },
      // A amortização guarda a quantidade que recebeu, mas não muda o saldo: a linha escreve R$ 0,00.
      { ...base, id: "t-ipca-2", kind: "amortization", trade_date: "2025-06-10", quantity: 90000, unit_price: null },
      { ...base, id: "t-ipca-3", kind: "adjustment", trade_date: "2025-12-01", quantity: 1200, unit_price: null },
    ];
    getDb().transactions.push(...book);
    const rendered = renderApp("carteira");
    await screen.findByRole("heading", { name: "A carteira está na meta?" });
    await rendered.user.click(screen.getByRole("button", { name: /Tesouro IPCA\+ 2035/ }));
    const dialog = await screen.findByRole("dialog", { name: "Tesouro IPCA+ 2035" });
    await rendered.user.click(within(dialog).getByRole("tab", { name: "Lançamentos" }));
    const ledger = within(dialog).getByRole("region", { name: "Lançamentos" });
    await within(ledger).findByText(/R\$\s85\.000,00/);

    await rendered.user.selectOptions(within(ledger).getByRole("combobox", { name: "Ordenar por" }), "Valor");
    expect(dates(ledger)).toEqual(["10/01/2025", "01/12/2025", "10/06/2025"]);
    expect(within(ledger).getAllByRole("listitem")[2]).toHaveTextContent(/R\$\s0,00/);
  });
});
