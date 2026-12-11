import { screen, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { renderApp } from "../../test/render";
import { server } from "../../test/server";

/*
 * Ordenar os lançamentos do ativo (docs/design.md, "Ordenar tabelas e
 * listas"): no navegador, sem pedir nada ao servidor (a rota não muda).
 * Dados FICTÍCIOS do livro de teste.
 */

const KEY = "prumo.sort.v1.ativo.lancamentos";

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
    expect(window.localStorage.getItem(KEY)).toBe('{"by":"trade_date","dir":"asc"}');
    await user.click(within(ledger).getByRole("button", { name: /^Sentido:/ }));
    expect(dates(ledger)).toEqual(["10/02/2026", "03/03/2025"]);
    expect(window.localStorage.getItem(KEY)).toBeNull();

    await user.selectOptions(select, "Quantidade");
    expect(window.localStorage.getItem(KEY)).toBe('{"by":"quantity","dir":"desc"}');
    await user.selectOptions(select, "Data (padrão)");
    expect(window.localStorage.getItem(KEY)).toBeNull();

    expect(paths.length).toBeGreaterThan(0);
    expect(paths.every((url) => !url.searchParams.has("sort") && !url.searchParams.has("direction"))).toBe(true);
  });
});
