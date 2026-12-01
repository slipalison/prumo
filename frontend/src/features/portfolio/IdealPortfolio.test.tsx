import { act, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { LivePrices } from "../../api/types";
import { FakeEventSource } from "../../test/eventSource";
import { defaultAssets, toPortfolio } from "../../test/fixtures";
import { renderApp } from "../../test/render";
import { getDb, resetDb } from "../../test/server";

async function openPortfolio() {
  const rendered = renderApp("carteira");
  await screen.findByRole("heading", { name: "A carteira está na meta?" });
  await screen.findByRole("region", { name: "Fundos Imobiliários" });
  return rendered;
}

/** A linha "N ativos abaixo do ideal", no cartão da Análise da faixa do topo. */
async function belowLine(): Promise<HTMLElement> {
  const analysis = await screen.findByRole("region", { name: "Análise da carteira" });
  return within(analysis).findByText(/abaixo do ideal$/);
}

const row = (region: HTMLElement, symbol: string) => within(region).getByRole("button", { name: new RegExp(symbol) });

/** O evento `prices` que o servidor mandaria para a carteira falsa de agora. */
function pricesNow(): LivePrices {
  const db = getDb();
  const portfolio = toPortfolio(db.assets, db.goals, db.checklists);
  return {
    total_value: portfolio.total_value,
    quotes_updated_at: portfolio.quotes_updated_at,
    classes: portfolio.classes,
    profit: portfolio.profit,
    assets: portfolio.assets.map(
      ({
        id,
        unit_price,
        currency,
        price_source,
        quote_updated_at,
        current_value,
        class_percent,
        ideal_class_percent,
        unrealized_gain,
        return_percent,
      }) => ({
        id,
        unit_price,
        currency,
        price_source,
        quote_updated_at,
        current_value,
        class_percent,
        ideal_class_percent,
        unrealized_gain,
        return_percent,
      }),
    ),
  };
}

/*
 * Fundos Imobiliários da carteira de exemplo: notas 6, 6, 4, 4 e uma negativa
 * (MXRF11, −2). O ideal é peso ÷ soma dos pesos de quem recebe (peso = nota +
 * 1; a negativa pesa 0): 7, 7, 5 e 5 de 24 — 29,2%, 29,2%, 20,8%, 20,8%.
 */
describe("Carteira: atual × ideal", () => {
  it("mostra a % atual, a % ideal e o selo só em quem está abaixo", async () => {
    await openPortfolio();
    const fiis = screen.getByRole("region", { name: "Fundos Imobiliários" });

    const knri = row(fiis, "KNRI11");
    expect(knri).toHaveTextContent("25,3% da classe");
    expect(knri).toHaveTextContent("ideal 29,2%");
    expect(within(knri).getByText("abaixo do ideal")).toBeInTheDocument();

    const hglg = row(fiis, "HGLG11");
    expect(hglg).toHaveTextContent("30,1% da classe");
    expect(hglg).toHaveTextContent("ideal 29,2%");
    expect(within(hglg).queryByText("abaixo do ideal")).not.toBeInTheDocument();

    // Acima do ideal: sem selo.
    const btlg = row(fiis, "BTLG11");
    expect(btlg).toHaveTextContent("ideal 20,8%");
    expect(within(btlg).queryByText("abaixo do ideal")).not.toBeInTheDocument();

    const trxf = row(fiis, "TRXF11");
    expect(trxf).toHaveTextContent("19,2% da classe");
    expect(within(trxf).getByText("abaixo do ideal")).toBeInTheDocument();
  });

  it("ativo de nota negativa não tem ideal: mostra a fatia que ocupa, a nota com o menos e o motivo", async () => {
    await openPortfolio();
    const fiis = screen.getByRole("region", { name: "Fundos Imobiliários" });
    const mxrf = row(fiis, "MXRF11");
    expect(mxrf).not.toHaveTextContent("ideal");
    expect(mxrf).toHaveTextContent(/\d+,\d% da classe/);
    expect(within(mxrf).getByText("fora do aporte: nota negativa")).toBeInTheDocument();
    expect(mxrf).toHaveTextContent("Nota −2");
    expect(within(mxrf).queryByRole("img", { name: "Sem nota" })).not.toBeInTheDocument();
  });

  it("ativo nunca avaliado fica sem nota (—), não com 0: sem ideal, com o aviso", async () => {
    const mxrf = getDb().assets.find((a) => a.symbol === "MXRF11");
    if (!mxrf) throw new Error("fixture sem MXRF11");
    mxrf.answers = {};
    await openPortfolio();
    const row11 = row(screen.getByRole("region", { name: "Fundos Imobiliários" }), "MXRF11");
    expect(row11).not.toHaveTextContent("ideal");
    expect(within(row11).getByRole("img", { name: "Sem nota" })).toBeInTheDocument();
    expect(row11).toHaveTextContent("Sem nota—");
    expect(row11).not.toHaveTextContent("Nota 0");
  });

  it("nota 0 avaliada recebe: tem ideal, com o menor peso", async () => {
    const mxrf = getDb().assets.find((a) => a.symbol === "MXRF11");
    if (!mxrf) throw new Error("fixture sem MXRF11");
    mxrf.answers = { r1: true, r2: false };
    await openPortfolio();
    const row11 = row(screen.getByRole("region", { name: "Fundos Imobiliários" }), "MXRF11");
    // Pesos 7, 7, 5, 5 e 1: 1/25.
    expect(row11).toHaveTextContent("ideal 4,0%");
    expect(row11).toHaveTextContent("Nota 0");
  });

  it("a barra é só desenho: o leitor de tela lê o texto, que diz atual e ideal", async () => {
    await openPortfolio();
    const knri = row(screen.getByRole("region", { name: "Fundos Imobiliários" }), "KNRI11");
    expect(knri.querySelector(".ideal-bar")).toHaveAttribute("aria-hidden", "true");
    expect(knri).toHaveTextContent(/25,3% da classe · ideal 29,2%/);
  });

  it("o topo diz quantos ativos estão abaixo do ideal, no cartão da Análise", async () => {
    await openPortfolio();
    // KNRI11 e TRXF11; as outras classes têm um ativo só, no ideal.
    const line = await belowLine();
    expect(line).toHaveTextContent("2 ativos abaixo do ideal");
    expect(within(line).getByRole("button", { name: "Sobre o ideal de cada ativo" })).toBeInTheDocument();
  });

  it("com um só, o texto vai no singular", async () => {
    // A TRXF11 sobe para R$ 60: chega na fatia dela, só a KNRI11 fica abaixo.
    const trxf = getDb().assets.find((a) => a.symbol === "TRXF11");
    if (!trxf) throw new Error("fixture sem TRXF11");
    trxf.quote_price = 60;
    await openPortfolio();
    expect(await belowLine()).toHaveTextContent("1 ativo abaixo do ideal");
  });

  it("com todos no ideal, avisa que nenhum está abaixo", async () => {
    resetDb({ assets: defaultAssets().filter((a) => a.asset_class !== "br_reits") });
    await openPortfolio();
    expect(await belowLine()).toHaveTextContent("Nenhum ativo abaixo do ideal");
  });

  it("sem ativo que receba aporte, a linha do topo não aparece", async () => {
    resetDb({ assets: [] });
    renderApp("carteira");
    await screen.findByRole("heading", { name: "A carteira está na meta?" });
    await screen.findByRole("region", { name: "Análise da carteira" });
    expect(screen.queryByText(/abaixo do ideal/)).not.toBeInTheDocument();
  });

  it("acompanha o preço ao vivo: o evento leva o ideal e o selo se acerta sozinho", async () => {
    await openPortfolio();
    await waitFor(() => expect(FakeEventSource.instances).toHaveLength(1));
    expect(await belowLine()).toHaveTextContent("2 ativos abaixo do ideal");

    // A TRXF11 sobe para R$ 60: chega na fatia dela, só a KNRI11 fica abaixo.
    const trxf = getDb().assets.find((a) => a.symbol === "TRXF11");
    if (!trxf) throw new Error("fixture sem TRXF11");
    trxf.quote_price = 60;
    act(() => FakeEventSource.latest().emit("prices", pricesNow()));

    await waitFor(async () => expect(await belowLine()).toHaveTextContent("1 ativo abaixo do ideal"));
    const fiis = screen.getByRole("region", { name: "Fundos Imobiliários" });
    expect(within(row(fiis, "TRXF11")).queryByText("abaixo do ideal")).not.toBeInTheDocument();
    expect(within(row(fiis, "KNRI11")).getByText("abaixo do ideal")).toBeInTheDocument();
  });

  it("um ativo que ganha preço no evento passa a ter ideal", async () => {
    const mxrf = getDb().assets.find((a) => a.symbol === "MXRF11");
    if (!mxrf) throw new Error("fixture sem MXRF11");
    mxrf.answers = {};
    mxrf.score_override = 4;
    mxrf.quote_price = null;
    await openPortfolio();
    await waitFor(() => expect(FakeEventSource.instances).toHaveLength(1));
    const fiis = screen.getByRole("region", { name: "Fundos Imobiliários" });
    expect(row(fiis, "MXRF11")).not.toHaveTextContent("ideal");

    mxrf.quote_price = 8.37;
    act(() => FakeEventSource.latest().emit("prices", pricesNow()));
    await waitFor(() => expect(row(fiis, "MXRF11")).toHaveTextContent(/ideal \d+,\d%/));
  });
});
