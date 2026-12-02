import { screen, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { HIDE_VALUES_KEY } from "../../lib/privacy";
import { setFundamentals } from "../../test/fundamentalsHandlers";
import { setFundamentalsHistory } from "../../test/fundamentalsHistoryHandlers";
import { renderApp, renderWithProviders } from "../../test/render";
import { sampleUs, sampleUsReit, usCompanyEntry, usHistory } from "../../test/usFundamentalsHandlers";
import { FundamentalsHistorySection } from "./FundamentalsHistory";
import { FundamentalsSection } from "./FundamentalsSection";
import { GAP_TEXT, UNSUPPORTED_TEXT } from "./fundamentalsText";

/** O número sob um rótulo da grade. */
function value(region: HTMLElement, label: string): HTMLElement {
  const term = within(region).getAllByText((_, el) => el?.tagName === "DT" && el.textContent?.startsWith(label) === true)[0];
  const dd = term?.parentElement?.querySelector("dd");
  if (!dd) throw new Error(`sem ${label}`);
  return dd;
}

describe("os fundamentos de uma empresa dos EUA (a SEC)", () => {
  it("mostra os números em dólar, o valor de mercado em reais e o que só os EUA têm", async () => {
    setFundamentals([usCompanyEntry("XMPL", sampleUs())]);
    renderWithProviders(<FundamentalsSection symbol="XMPL" assetClass="intl_stocks" price={400} />);
    const section = await screen.findByRole("region", { name: "Fundamentos" });
    await within(section).findByText(/Mercado: o preço do Yahoo/);
    expect(value(section, "Receita líquida")).toHaveTextContent("US$");
    expect(value(section, "Valor de mercado")).toHaveTextContent(/US\$.*≈ R\$/);
    expect(value(section, "Shareholder yield")).toHaveTextContent("3,5%");
    expect(value(section, "FCF yield")).toHaveTextContent("6,3%");
    expect(value(section, "Fluxo de caixa livre")).toHaveTextContent("US$");
    expect(value(section, "LPA diluído")).toHaveTextContent("19,80");
    // A empresa comum não tem o bloco do FFO.
    expect(within(section).queryByText("Dividendos ÷ FFO")).toBeNull();
  });

  it("no REIT, o FFO vem primeiro e o P/L é contexto; o AFFO diz por que não sai", async () => {
    setFundamentals([usCompanyEntry("XREIT", sampleUsReit())]);
    renderWithProviders(<FundamentalsSection symbol="XREIT" assetClass="us_reits" price={54} />);
    const section = await screen.findByRole("region", { name: "Fundamentos" });
    await within(section).findByText(/definição da Nareit/);
    expect(value(section, "P/FFO")).toHaveTextContent("15,0×");
    expect(value(section, "Dividendos ÷ FFO")).toHaveTextContent("75,0%");
    expect(value(section, "AFFO")).toHaveTextContent(GAP_TEXT.not_computable);
    const dts = Array.from(section.querySelectorAll("dt")).map((dt) => dt.textContent ?? "");
    expect(dts).toContain("P/L (contexto)");
    expect(section).toHaveTextContent("O REIT vale em bolsa 15,0× o FFO dos 12 meses e pagou em dividendos 75% do FFO.");
    expect(section).toHaveTextContent(/impairment de imóveis US\$/);
  });

  it("classes de ação e ADR: diz por que o valor de mercado não sai", async () => {
    const base = sampleUs();
    setFundamentals([
      usCompanyEntry(
        "XMPL-B",
        sampleUs({
          shares: { ...base.shares, gap: "share_classes", other_classes: ["XMPL-A"] },
          market: { ...base.market, market_cap: { value: null, gap: "share_classes" }, market_cap_brl: { value: null, gap: "share_classes" } },
        }),
      ),
    ]);
    renderWithProviders(<FundamentalsSection symbol="XMPL-B" assetClass="intl_stocks" price={400} />);
    const section = await screen.findByRole("region", { name: "Fundamentos" });
    expect(await within(section).findByText(/Mais de uma classe de ação listada \(XMPL-A além desta\)/)).toBeInTheDocument();
  });

  it("sem a SEC: o motivo; buscando: diz que a SEC lê em seguida", async () => {
    setFundamentals([{ asset_id: "x", symbol: "XMPL", kind: "unsupported", company: null, fund: null, reason: "sec_disabled" }]);
    renderWithProviders(<FundamentalsSection symbol="XMPL" assetClass="intl_stocks" price={null} />);
    expect(await screen.findByText(UNSUPPORTED_TEXT.sec_disabled)).toBeInTheDocument();
  });

  it("buscando: a mensagem é a da SEC", async () => {
    renderWithProviders(<FundamentalsSection symbol="ZZZZ" assetClass="us_reits" price={null} />);
    expect(await screen.findByText(/Buscando os balanços na SEC/)).toBeInTheDocument();
  });

  it("com o olho fechado, o dólar também some", async () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    setFundamentals([usCompanyEntry("XMPL", sampleUs({ stale: true }))]);
    renderWithProviders(<FundamentalsSection symbol="XMPL" assetClass="intl_stocks" price={400} />);
    const section = await screen.findByRole("region", { name: "Fundamentos" });
    await within(section).findByText(/Mercado: o preço do Yahoo/);
    expect(value(section, "Receita líquida")).toHaveTextContent("US$ ••••");
    expect(section).toHaveTextContent("A última leitura da SEC não deu certo");
  });
});

describe("o histórico ano a ano de uma empresa dos EUA", () => {
  it("abre com o lucro e tem as linhas de caixa e acionistas, em dólares", async () => {
    setFundamentalsHistory("XMPL", usHistory("XMPL", false));
    renderWithProviders(<FundamentalsHistorySection symbol="XMPL" assetClass="intl_stocks" />);
    const panel = await screen.findByRole("region", { name: /O lucro cresceu/ });
    expect(within(panel).getByText(/valores em dólares/)).toBeInTheDocument();
    expect(within(panel).getByRole("rowheader", { name: /Fluxo de caixa livre/ })).toBeInTheDocument();
    expect(within(panel).queryByRole("rowheader", { name: /P\/FFO/ })).toBeNull();
  });

  it("no REIT, abre com o FFO", async () => {
    setFundamentalsHistory("XREIT", usHistory("XREIT", true));
    renderWithProviders(<FundamentalsHistorySection symbol="XREIT" assetClass="us_reits" />);
    const panel = await screen.findByRole("region", { name: /O FFO cresceu/ });
    expect(within(panel).getByRole("rowheader", { name: /P\/FFO/ })).toBeInTheDocument();
  });
});

describe("a página de um papel dos EUA", () => {
  it("abre pelo ticker, com o preço em dólar e em reais", async () => {
    setFundamentals([usCompanyEntry("XMPL", sampleUs())]);
    renderApp("mercado/ativo/XMPL");
    expect(await screen.findByRole("heading", { name: "XMPL · Exemplo Corp", level: 1 })).toBeInTheDocument();
    expect(document.body.textContent).toMatch(/XMPL está a US\$\s?400,00 \(R\$\s?2\.200,00\)/);
    expect(screen.getByText("Ação dos EUA · Electronic Computers")).toBeInTheDocument();
  });

  it("o REIT abre como REIT", async () => {
    renderApp("mercado/ativo/XREIT");
    expect(await screen.findByText(/^REIT dos EUA/)).toBeInTheDocument();
  });

  it("ticker que não existe: diz o que a página cobre", async () => {
    renderApp("mercado/ativo/NADA");
    expect(await screen.findByRole("heading", { name: "Não encontrei NADA na B3 nem nos EUA" })).toBeInTheDocument();
  });
});
