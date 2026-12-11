import { screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { describe, expect, it } from "vitest";
import { MASK_BRL } from "../../lib/money";
import { HIDE_VALUES_KEY } from "../../lib/privacy";
import {
  knownFigure,
  missingFigure,
  sampleCompanyHistory,
  sampleCompanyYear,
  sampleFundHistory,
  sampleHoldingDiscount,
  setFundamentalsHistory,
  setHoldingView,
} from "../../test/fundamentalsHistoryHandlers";
import { renderApp, renderWithProviders } from "../../test/render";
import { server } from "../../test/server";
import { FundamentalsHistorySection, FundamentalsYearly } from "./FundamentalsHistory";
import { valueText, yearSpan } from "./historyText";
import { HoldingDiscountSection } from "./HoldingDiscountSection";
import { STAKE_ISSUE_TEXT } from "./historyStory";
import { createMoney } from "../../lib/money";

function companyWith(years = [2021, 2022, 2023, 2024, 2025].map((y) => sampleCompanyYear(y))) {
  setFundamentalsHistory("INDU3", { symbol: "INDU3", kind: "company", company: sampleCompanyHistory(years), fund: null, reason: null });
}

describe("o histórico ano a ano de uma companhia", () => {
  it("abre a tabela inteira, anos nas colunas, com o título-conclusão do lucro", async () => {
    companyWith();
    renderWithProviders(<FundamentalsHistorySection symbol="INDU3" assetClass="br_stocks" />);
    const panel = await screen.findByRole("region", { name: "O lucro cresceu em cada um dos últimos 4 anos" });
    const table = within(panel).getByRole("table", { name: "Indicadores de INDU3 por ano" });
    const headers = within(table).getAllByRole("columnheader").map((h) => h.textContent);
    // O mais novo primeiro.
    expect(headers).toEqual(["Indicador", "2025", "2024", "2023", "2022", "2021"]);
    expect(within(table).getByRole("rowheader", { name: /ROIC/ })).toBeInTheDocument();
    expect(within(table).getAllByText("14,0%").length).toBeGreaterThan(0);
    expect(within(panel).getByText(/Exercícios de 2021 a 2025/)).toBeInTheDocument();
  });

  it("no gráfico, troca o indicador e o título acompanha", async () => {
    companyWith([
      sampleCompanyYear(2022, { roe: knownFigure(0.2) }),
      sampleCompanyYear(2023, { roe: knownFigure(0.18) }),
      { year: 2024, figures: null },
      sampleCompanyYear(2025, { roe: missingFigure("non_positive_base") }),
    ]);
    const { user } = renderWithProviders(<FundamentalsHistorySection symbol="INDU3" assetClass="br_stocks" />);
    await screen.findByRole("table");
    await user.click(screen.getByRole("button", { name: "Gráfico" }));
    await user.selectOptions(screen.getByRole("combobox", { name: "Indicador" }), "roe");
    const panel = await screen.findByRole("region", { name: "O ROE não subiu em 2023 contra 2022" });
    const chart = within(panel).getByRole("img");
    expect(chart).toHaveAccessibleName(/2022: 20,0%; 2023: 18,0%; 2024: —; 2025: —/);
    // O ano sem número é uma marca vazada, não uma barra zero.
    expect(within(panel).getAllByTestId("year-bars-gap")).toHaveLength(2);
    expect(within(panel).getByRole("table", { name: "ROE por ano" })).toBeInTheDocument();
  });

  it("com o olho fechado, nenhum R$ na tabela nem no gráfico", async () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    companyWith();
    const { user } = renderWithProviders(<FundamentalsHistorySection symbol="INDU3" assetClass="br_stocks" />);
    const table = await screen.findByRole("table");
    expect(within(table).queryByText(/R\$\s?\d/)).toBeNull();
    expect(within(table).getAllByText(MASK_BRL).length).toBeGreaterThan(0);
    await user.click(screen.getByRole("button", { name: "Gráfico" }));
    await user.selectOptions(screen.getByRole("combobox", { name: "Indicador" }), "revenue");
    expect(screen.getByRole("img")).not.toHaveAccessibleName(/R\$\s?\d/);
    window.localStorage.removeItem(HIDE_VALUES_KEY);
  });

  it("sem ano fechado ou sem fonte, diz por quê", async () => {
    setFundamentalsHistory("XPTO3", { symbol: "XPTO3", kind: "unsupported", company: null, fund: null, reason: "no_cvm_code" });
    renderWithProviders(<FundamentalsHistorySection symbol="XPTO3" assetClass="br_stocks" />);
    expect(await screen.findByText(/A B3 não informa código CVM/)).toBeInTheDocument();
  });

  it("erro do servidor não derruba a folha", async () => {
    server.use(http.get("/api/v1/fundamentals/history", () => HttpResponse.json({}, { status: 500 })));
    renderWithProviders(<FundamentalsHistorySection symbol="INDU3" assetClass="br_stocks" />);
    expect(await screen.findByText("Não consegui carregar o histórico agora.")).toBeInTheDocument();
  });
});

describe("o histórico ano a ano de um FII", () => {
  it("mostra rendimento, DY, P/VP e vacância por ano", async () => {
    setFundamentalsHistory("FICT11", { symbol: "FICT11", kind: "fund", company: null, fund: sampleFundHistory(), reason: null });
    renderWithProviders(<FundamentalsHistorySection symbol="FICT11" assetClass="br_reits" />);
    const panel = await screen.findByRole("region", { name: "O rendimento por cota cresceu em cada um dos últimos 4 anos" });
    const table = within(panel).getByRole("table");
    expect(within(table).getByRole("rowheader", { name: /Vacância física/ })).toBeInTheDocument();
    expect(within(table).getAllByText("8,5%").length).toBe(5);
  });

  it("FII sem ano fechado", async () => {
    renderWithProviders(<FundamentalsHistorySection symbol="NOVO11" assetClass="br_reits" />);
    expect(await screen.findByText("A CVM ainda não tem um ano fechado deste ativo.")).toBeInTheDocument();
  });
});

describe("o desconto de holding", () => {
  it("compara a holding com as participações e diz o que ficou fora", async () => {
    setHoldingView("HOLD4", { symbol: "HOLD4", kind: "holding", holding: sampleHoldingDiscount(), reason: null });
    const { user } = renderWithProviders(<HoldingDiscountSection symbol="HOLD4" />);
    const panel = await screen.findByRole("region", { name: "A holding vale 20,0% menos que as participações listadas" });
    expect(within(panel).getByRole("img")).toHaveAccessibleName(/Participações listadas: R\$\s?100\sbi/);
    expect(within(panel).getByText("Fora da conta")).toBeInTheDocument();
    expect(within(panel).getByText(new RegExp(STAKE_ISSUE_TEXT.quantity_not_declared.slice(0, 30)))).toBeInTheDocument();
    await user.click(within(panel).getByRole("button", { name: "Composição" }));
    const table = within(panel).getByRole("table", { name: /^Composição das participações listadas/ });
    expect(within(table).getByText(/BFIC3/)).toBeInTheDocument();
    expect(within(table).getByText("90,0%")).toBeInTheDocument();
  });

  it("a composição abre pelo valor, como o servidor manda, e ordena pelo nome; Fora da conta ordena à parte", async () => {
    setHoldingView("HOLD4", { symbol: "HOLD4", kind: "holding", holding: sampleHoldingDiscount(), reason: null });
    const { user } = renderWithProviders(<HoldingDiscountSection symbol="HOLD4" />);
    const panel = await screen.findByRole("region", { name: /A holding vale 20,0% menos/ });
    // Fora da conta: na ordem do informe, com o seu "Ordenar por" ao lado do título.
    const outside = () => [...panel.querySelectorAll(".holding-outside li strong")].map((node) => node.textContent);
    expect(outside()).toEqual(["SANEAMENTO FICTICIO S.A.", "MINERADORA FICTICIA S.A."]);
    const outsidePick = within(panel).getByRole("combobox", { name: "Ordenar por" });
    expect(within(outsidePick).getByRole("option", { name: "Padrão: na ordem do informe" })).toBeInTheDocument();
    await user.selectOptions(outsidePick, "Participação");
    expect(outside()).toEqual(["MINERADORA FICTICIA S.A.", "SANEAMENTO FICTICIO S.A."]);
    expect(localStorage.getItem("prumo.sort.v1.ativo.holding-fora")).toBe('{"by":"name","dir":"asc"}');
    // A composição: Valor ativo ao abrir; o nome ordena de A a Z.
    await user.click(within(panel).getByRole("button", { name: "Composição" }));
    const table = within(panel).getByRole("table", { name: /^Composição das participações listadas/ });
    const names = () => within(table).getAllByRole("rowheader").map((cell) => cell.textContent);
    expect(names()).toEqual(["BANCO FICTICIO S.A.", "INDUSTRIA FICTICIA S.A."]);
    expect(within(table).getByRole("columnheader", { name: /^Valor/ })).toHaveAttribute("aria-sort", "descending");
    expect(within(table).queryByRole("button", { name: "Ações" })).not.toBeInTheDocument();
    expect(within(table).queryByRole("button", { name: "Cotação" })).not.toBeInTheDocument();
    await user.click(within(table).getByRole("button", { name: "Participação" }));
    expect(names()).toEqual(["BANCO FICTICIO S.A.", "INDUSTRIA FICTICIA S.A."]);
    await user.click(within(table).getByRole("button", { name: "Participação" }));
    expect(names()).toEqual(["INDUSTRIA FICTICIA S.A.", "BANCO FICTICIO S.A."]);
    expect(localStorage.getItem("prumo.sort.v1.ativo.holding")).toBe('{"by":"name","dir":"desc"}');
  });

  it("com o olho fechado, sem R$ nem quantidade", async () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    setHoldingView("HOLD4", { symbol: "HOLD4", kind: "holding", holding: sampleHoldingDiscount(), reason: null });
    const { user } = renderWithProviders(<HoldingDiscountSection symbol="HOLD4" />);
    const panel = await screen.findByRole("region", { name: /A holding vale 20,0% menos/ });
    expect(within(panel).getByRole("img")).not.toHaveAccessibleName(/R\$\s?\d/);
    await user.click(within(panel).getByRole("button", { name: "Composição" }));
    expect(within(panel).queryByText(/R\$\s?\d/)).toBeNull();
    expect(within(panel).queryByText(/4\.000\.000\.000/)).toBeNull();
    window.localStorage.removeItem(HIDE_VALUES_KEY);
  });

  it("sem a conta completa, diz o motivo e não dá o número", async () => {
    setHoldingView("HOLD4", {
      symbol: "HOLD4",
      kind: "holding",
      holding: sampleHoldingDiscount({ discount: null, gap: "incomplete_stakes", holding_value: null }),
      reason: null,
    });
    renderWithProviders(<HoldingDiscountSection symbol="HOLD4" />);
    expect(await screen.findByRole("region", { name: "Desconto de holding" })).toBeInTheDocument();
    expect(screen.getByText(/Alguma participação listada ficou fora da conta/)).toBeInTheDocument();
  });

  it("em quem não é holding, nada aparece", async () => {
    renderWithProviders(<HoldingDiscountSection symbol="INDU3" />);
    await waitFor(() => expect(screen.queryByRole("region")).toBeNull());
  });
});

describe("na folha do ativo", () => {
  it("monta o histórico pela linha da folha, só em ação e FII", async () => {
    const empty = renderWithProviders(<FundamentalsYearly symbol={null} assetClass="br_stocks" />);
    expect(empty.container.querySelector(".fy-sections")).toBeNull();
    empty.unmount();
    const crypto = renderWithProviders(<FundamentalsYearly symbol="BTC" assetClass="crypto" />);
    expect(crypto.container.querySelector(".fy-sections")).toBeNull();
    crypto.unmount();
    const rendered = renderApp("carteira");
    await screen.findByRole("heading", { name: "A carteira está na meta?" });
    const [opener] = screen.getAllByRole("button", { name: /ITSA4/ });
    if (!opener) throw new Error("sem o botão do ITSA4");
    await rendered.user.click(opener);
    const dialog = await screen.findByRole("dialog");
    await rendered.user.click(within(dialog).getByRole("tab", { name: "Fundamentos" }));
    expect(await within(dialog).findByText("A CVM ainda não tem um ano fechado deste ativo.")).toBeInTheDocument();
  });

  it("formata cada unidade e o intervalo de anos", () => {
    const money = createMoney(false);
    expect(valueText(money, "percent", 0.125)).toBe("12,5%");
    expect(valueText(money, "multiple", 3.21)).toBe("3,2×");
    expect(valueText(money, "ratio", 0.951)).toBe("0,95");
    expect(valueText(money, "price", 12.5)).toMatch(/R\$\s?12,50/);
    expect(valueText(createMoney(true), "money", 1e9)).toBe(MASK_BRL);
    expect(yearSpan([])).toBe("");
    expect(yearSpan([2025])).toBe("2025");
    expect(yearSpan([2016, 2025])).toBe("2016 a 2025");
  });
});
