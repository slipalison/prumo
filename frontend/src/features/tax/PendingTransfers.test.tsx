import { screen, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { describe, expect, it } from "vitest";
import type { PendingTransfer } from "../../api/taxTypes";
import { MASK_BRL } from "../../lib/money";
import { HIDE_VALUES_KEY } from "../../lib/privacy";
import { renderScopedApp } from "../../test/render";
import { useTwoPortfolios } from "../../test/scope";
import { server } from "../../test/server";
import { sampleMonths } from "../../test/taxHandlers";

const pending: PendingTransfer[] = [
  {
    symbol: "FICT11",
    date: "2026-07-01",
    quantity: 50,
    unit_cost: 100,
    direction: "out",
    counterpart: "other_taxpayer",
    portfolio: "Minha carteira",
    counterpart_portfolio: "Da Ana",
    counterpart_taxpayer: "Ana",
  },
  {
    symbol: "FAKE3",
    date: "2026-08-10",
    quantity: 10,
    unit_cost: null,
    direction: "in",
    counterpart: "not_taxed",
    portfolio: "Minha carteira",
    counterpart_portfolio: "Reserva",
    counterpart_taxpayer: null,
  },
];

function withPending(taxpayer = { id: "t1", name: "Eu", is_self: true }) {
  server.use(
    http.get("/api/v1/tax/months", ({ request }) => {
      const year = Number(new URL(request.url).searchParams.get("year") ?? 2026);
      return HttpResponse.json({ ...sampleMonths(year), taxpayer, pending_transfers: pending, doubts: ["transfer_between_taxpayers"] });
    }),
  );
}

describe("IR por titular na tela de Impostos", () => {
  it("diz de quem é a apuração e mostra as transferências entre titulares, com a dúvida 5.15", async () => {
    useTwoPortfolios();
    withPending();
    renderScopedApp("ajustes/impostos");
    expect(await screen.findByText("Seu IR")).toBeInTheDocument();
    const panel = await screen.findByRole("region", { name: "2 transferências entre titulares sem imposto calculado" });
    const items = within(panel).getAllByRole("listitem");
    expect(items[0]).toHaveTextContent("FICT11 · 01/07/2026 · 50 a R$ 100,00 cada");
    expect(items[0]).toHaveTextContent("de Minha carteira para Da Ana (de Ana)");
    expect(items[1]).toHaveTextContent("10 a custo desconhecido");
    expect(items[1]).toHaveTextContent("de Reserva (fora do IR) para Minha carteira");
    expect(within(panel).getByRole("button", { name: "Ponto a confirmar com contador: transferência entre titulares" })).toBeInTheDocument();
  });

  it("titular que não é o \"Eu\" aparece pelo nome; o olho fechado esconde quantidade e custo", async () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    withPending({ id: "t2", name: "Ana", is_self: false });
    renderScopedApp("ajustes/impostos");
    expect(await screen.findByText("IR de Ana")).toBeInTheDocument();
    const panel = await screen.findByRole("region", { name: /transferências entre titulares/ });
    expect(panel.textContent).not.toMatch(/R\$\s*\d/);
    expect(panel).toHaveTextContent(MASK_BRL);
    expect(panel).not.toHaveTextContent("50 a");
  });
});
