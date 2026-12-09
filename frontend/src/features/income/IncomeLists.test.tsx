import { screen, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { describe, expect, it } from "vitest";
import { sampleEvent, sampleSummary } from "../../test/incomeHandlers";
import { renderApp } from "../../test/render";
import { server } from "../../test/server";

/*
 * Amortização devolve capital, não é renda: fica no livro de proventos e fora
 * de toda soma de renda recebida (o servidor já não a soma). A linha diz isso.
 */
describe("Renda › Proventos lançados: a amortização", () => {
  it("aparece no livro como devolução de capital; o rendimento segue com o nome de sempre", async () => {
    const amortization = sampleEvent({ id: "e-amort", kind: "amortization", net: 50, gross: 50, amount_per_unit: 5 });
    server.use(
      http.get("/api/v1/income/summary", () => HttpResponse.json(sampleSummary())),
      http.get("/api/v1/income", () => HttpResponse.json([amortization, sampleEvent({ id: "e-reit", pay_date: "2026-10-14" })])),
    );
    renderApp("renda");
    const ledger = await screen.findByRole("region", { name: "Proventos lançados" });
    expect(await within(ledger).findByText(/Amortização \(devolução de capital\)/)).toBeInTheDocument();
    expect(within(ledger).getByText(/· Rendimento/)).toBeInTheDocument();
  });
});
