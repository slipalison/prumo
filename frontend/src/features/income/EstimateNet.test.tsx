import { screen, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { describe, expect, it } from "vitest";
import type { IncomeSummary } from "../../api/incomeTypes";
import { emptySummary, estimateAsset, estimateOf } from "../../test/incomeHandlers";
import { renderApp } from "../../test/render";
import { server } from "../../test/server";

/**
 * Carteira FICTÍCIA: uma ação pela B3 com JCP (líquido ≠ bruto) e acima do
 * habitual, um FII pela B3 com 3 anos de histórico e uma ação pelo Yahoo, que
 * a B3 não tinha.
 */
function netSummary(): IncomeSummary {
  const summary = emptySummary();
  summary.estimate = estimateOf([
    estimateAsset({
      asset_id: "a-abcd",
      symbol: "ABCD4",
      display_name: "Empresa Fictícia",
      quantity: 120,
      per_unit_12m: 1.825,
      per_unit_12m_gross: 2,
      monthly: 18.25,
      monthly_gross: 20,
      usual: { years: 5, per_unit_year: 1.095, per_unit_year_gross: 1.2, monthly: 10.95, monthly_gross: 12 },
      above_usual: true,
    }),
    estimateAsset({
      asset_id: "a-fict",
      symbol: "FICT11",
      display_name: "Fundo Fictício",
      quantity: 10,
      per_unit_12m: 12,
      monthly: 10,
      usual: { years: 3, per_unit_year: 11.5, per_unit_year_gross: 11.5, monthly: 9.58, monthly_gross: 9.58 },
    }),
    estimateAsset({
      asset_id: "a-wxyz",
      symbol: "WXYZ3",
      display_name: "Outra Fictícia",
      quantity: 100,
      per_unit_12m: 2.4,
      monthly: 20,
      source: "yahoo",
    }),
  ]);
  return summary;
}

async function openEstimate(summary: IncomeSummary) {
  server.use(http.get("/api/v1/income/summary", () => HttpResponse.json(summary)));
  const rendered = renderApp("renda");
  const panel = await screen.findByRole("region", { name: /carteira de hoje/ });
  return { ...rendered, panel };
}

/** A linha de um ativo na tabela (o cabeçalho da linha tem o código). */
function rowOf(root: HTMLElement, symbol: string): HTMLElement {
  const header = within(root)
    .getAllByRole("rowheader")
    .find((th) => th.textContent?.includes(symbol));
  if (!header?.parentElement) throw new Error(`sem linha de ${symbol}`);
  return header.parentElement;
}

describe("Estimativa líquida", () => {
  it("o líquido em destaque, o bruto menor ao lado, no total e em cada ativo", async () => {
    const { panel } = await openEstimate(netSummary());
    // O líquido é o título (menor que o recebido do topo); o bruto vai no subtítulo.
    expect(panel).toHaveAccessibleName(/^~R\$\s[\d.,]+ por mês com a carteira de hoje$/);
    expect(panel).toHaveAccessibleDescription(/^Por mês, líquido do IR retido na fonte; bruto ~R\$\s50,00$/);
    const stock = rowOf(panel, "ABCD4");
    expect(within(stock).getByText(/^~R\$\s18,25$/).tagName).toBe("STRONG");
    expect(within(stock).getByText(/^bruto R\$\s20,00$/)).toBeInTheDocument();
    // Sem JCP, líquido = bruto: o bruto não se repete.
    expect(within(rowOf(panel, "FICT11")).queryByText(/^bruto/)).not.toBeInTheDocument();
  });

  it("cada ativo diz a fonte num rótulo pequeno, com o significado para o leitor de tela", async () => {
    const { panel } = await openEstimate(netSummary());
    expect(rowOf(panel, "ABCD4")).toHaveTextContent(/B3, fonte: anúncios da B3/);
    expect(rowOf(panel, "WXYZ3")).toHaveTextContent(/Yahoo, fonte: Yahoo~R\$/);
  });

  it("a média de até 5 anos e a marca acima do habitual, com texto, ícone e o total marcado", async () => {
    const { panel, user } = await openEstimate(netSummary());
    const stock = rowOf(panel, "ABCD4");
    expect(within(stock).getByText(/^~R\$\s10,95$/)).toBeInTheDocument();
    // No painel, estreito, a marca diz "acima" com o ícone; o leitor de tela ouve "acima do habitual".
    const tag = stock.querySelector(".estimate__above-tag");
    expect(tag).toHaveTextContent(/^acima do habitual$/);
    expect(tag?.querySelector("svg")).not.toBeNull();
    expect(rowOf(panel, "FICT11").querySelector(".estimate__above-tag")).toBeNull();
    // Menos de cinco anos de histórico: a média diz quantos.
    expect(within(rowOf(panel, "FICT11")).getByText("3 anos")).toBeInTheDocument();
    expect(within(rowOf(panel, "WXYZ3")).getByText("histórico curto")).toBeInTheDocument();

    expect(panel).toHaveTextContent(/~R\$\s18,25\/mês de um ativo acima do habitual/);
    await user.click(within(panel).getByRole("button", { name: "O que é acima do habitual" }));
    const tips = within(panel)
      .getAllByRole("status")
      .map((tip) => tip.textContent)
      .join(" ");
    expect(tips).toMatch(/antecipações.*a estimativa pode cair quando eles saírem da janela/i);
  });

  it("a folha tem por cota líquido e bruto e o total com o que vem de ativos acima do habitual", async () => {
    const summary = netSummary();
    // Mais de quatro ativos para o "Ver todos" aparecer.
    summary.estimate = estimateOf([
      ...summary.estimate.assets,
      ...[1, 2, 3].map((i) =>
        estimateAsset({ asset_id: `a-x${i}`, symbol: `XTRA${i}`, display_name: `Extra ${i}`, quantity: 1, per_unit_12m: 12, monthly: i }),
      ),
    ]);
    const { panel, user } = await openEstimate(summary);
    await user.click(within(panel).getByRole("button", { name: "Ver todos os 6 ativos" }));
    const dialog = await screen.findByRole("dialog", { name: "Estimativa por ativo" });
    const stock = rowOf(dialog, "ABCD4");
    expect(within(stock).getByText(/^~R\$\s1,8\d$/)).toBeInTheDocument();
    expect(within(stock).getByText(/^bruto R\$\s2,00$/)).toBeInTheDocument();
    expect(dialog).toHaveTextContent(/~R\$\s54,25 por mês, líquido \(bruto ~R\$\s56,00\), 6 ativos/);
    expect(dialog).toHaveTextContent(/~R\$\s18,25\/mês de um ativo acima do habitual/);
    // Na folha a marca vem por extenso.
    expect(within(stock).getByText("acima do habitual")).toBeInTheDocument();
  });

  it("sem ninguém acima do habitual, a linha do total não aparece", async () => {
    const summary = netSummary();
    summary.estimate = estimateOf(summary.estimate.assets.map((a) => ({ ...a, above_usual: false })));
    const { panel } = await openEstimate(summary);
    expect(panel).not.toHaveTextContent(/acima/);
    expect(within(panel).queryByRole("button", { name: "O que é acima do habitual" })).not.toBeInTheDocument();
  });

  it("com dois ou mais marcados, o total diz quantos", async () => {
    const summary = netSummary();
    summary.estimate = estimateOf(summary.estimate.assets.map((a) => ({ ...a, above_usual: a.symbol !== "WXYZ3" })));
    const { panel } = await openEstimate(summary);
    expect(panel).toHaveTextContent(/~R\$\s28,25\/mês de 2 ativos acima do habitual/);
  });

  it("a folha separa o último pagamento por cota da soma do ano, cada um com o nome, o porquê no ⓘ e a ordem", async () => {
    // Valores FICTÍCIOS: um fundo que paga R$ 0,10 por mês soma R$ 1,20 no ano.
    const summary = emptySummary();
    const day = (pay: string | null, record: string | null, ex: string) => ({ record_date: record, ex_date: ex, pay_date: pay });
    summary.estimate = estimateOf([
      estimateAsset({
        asset_id: "a-fund",
        symbol: "FUND11",
        display_name: "Fundo Fictício Mensal",
        quantity: 1000,
        per_unit_12m: 1.2,
        monthly: 100,
        last_payment: { per_unit: 0.1, per_unit_gross: 0.1, ...day("2026-11-14", "2026-10-31", "2026-11-03") },
      }),
      estimateAsset({
        asset_id: "a-abcd",
        symbol: "ABCD4",
        display_name: "Empresa Fictícia",
        quantity: 120,
        per_unit_12m: 1.8,
        per_unit_12m_gross: 2,
        monthly: 18,
        monthly_gross: 20,
        last_payment: { per_unit: 0.75, per_unit_gross: 0.8, ...day("2026-12-10", "2026-10-15", "2026-10-16") },
      }),
      estimateAsset({
        asset_id: "a-wxyz",
        symbol: "WXYZ3",
        display_name: "Outra Fictícia",
        quantity: 100,
        per_unit_12m: 2.4,
        monthly: 20,
        source: "yahoo",
        last_payment: { per_unit: 0.6, per_unit_gross: 0.6, ...day(null, null, "2026-10-20") },
      }),
      estimateAsset({
        asset_id: "a-open",
        symbol: "OPEN3",
        display_name: "Aberta Fictícia",
        quantity: 50,
        per_unit_12m: 1.2,
        monthly: 5,
        last_payment: { per_unit: 0.3, per_unit_gross: 0.3, ...day(null, "2026-10-31", "2026-11-03") },
      }),
      estimateAsset({ asset_id: "a-none", symbol: "NADA3", display_name: "Nada Fictícia", quantity: 10, per_unit_12m: 0.6, monthly: 0.5, last_payment: null }),
    ]);
    const { panel, user } = await openEstimate(summary);
    await user.click(within(panel).getByRole("button", { name: "Ver todos os 5 ativos" }));
    const dialog = await screen.findByRole("dialog", { name: "Estimativa por ativo" });
    expect(dialog).toHaveAccessibleDescription(/Último, por cota é o valor do pagamento mais recente; por cota em 12 meses é a soma/);
    const table = within(dialog).getByRole("table", { name: /^Estimativa de renda por ativo/ });
    // As duas visões à vista, cada uma com o próprio nome: nenhuma coluna é só "Por cota".
    expect(within(table).getByRole("columnheader", { name: /^Último, por cota/ })).toBeInTheDocument();
    expect(within(table).getByRole("columnheader", { name: /^Por cota em 12 meses/ })).toBeInTheDocument();
    expect(within(table).queryByRole("columnheader", { name: /^Por cota$/ })).not.toBeInTheDocument();
    const cell = (symbol: string, label: string) => rowOf(dialog, symbol).querySelector(`td[data-label="${label}"]`);
    expect(cell("FUND11", "Último, por cota")).toHaveTextContent(/^~R\$\s0,10pago em 14\/11$/);
    expect(cell("FUND11", "Por cota em 12 meses")).toHaveTextContent(/^~R\$\s1,20$/);
    expect(cell("ABCD4", "Último, por cota")).toHaveTextContent(/^~R\$\s0,75bruto R\$\s0,80a pagar em 10\/12$/);
    expect(cell("WXYZ3", "Último, por cota")).toHaveTextContent("data ex 20/10");
    expect(cell("OPEN3", "Último, por cota")).toHaveTextContent("data com 31/10, pagamento a definir");
    expect(cell("NADA3", "Último, por cota")).toHaveTextContent(/^sem pagamento nos 12 meses$/);

    await user.click(within(table).getByRole("button", { name: "Sobre o último pagamento por cota" }));
    expect(await within(dialog).findByText(/^O valor de um pagamento: o mais recente dos últimos 12 meses/)).toBeInTheDocument();
    await user.click(within(table).getByRole("button", { name: "Sobre o por cota em 12 meses" }));
    expect(await within(dialog).findByText(/^A soma de tudo o que a cota pagou nos últimos 12 meses/)).toBeInTheDocument();

    // Ordena pelo último pagamento; quem não pagou nos 12 meses vai para o fim.
    const symbols = () => within(table).getAllByRole("rowheader").map((th) => /[A-Z]{4}\d{1,2}/.exec(th.textContent ?? "")?.[0]);
    await user.click(within(table).getByRole("button", { name: "Último, por cota" }));
    expect(symbols()).toEqual(["ABCD4", "WXYZ3", "OPEN3", "FUND11", "NADA3"]);
    await user.click(within(table).getByRole("button", { name: "Último, por cota" }));
    expect(symbols()).toEqual(["FUND11", "OPEN3", "WXYZ3", "ABCD4", "NADA3"]);
  });
});
