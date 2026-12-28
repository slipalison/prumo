import { screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { describe, expect, it } from "vitest";
import { formatBRL } from "../../lib/format";
import { MASK_BRL } from "../../lib/money";
import { HIDE_VALUES_KEY } from "../../lib/privacy";
import {
  sampleCompanyHistory,
  sampleHoldingDiscount,
  setFundamentalsHistory,
  setHoldingView,
} from "../../test/fundamentalsHistoryHandlers";
import { failMarket, followSymbols, screenRequests, setMarketUniverse } from "../../test/marketHandlers";
import { failMovement, setMovementScenario } from "../../test/movementHandlers";
import { followsOn } from "../../test/quoteDays";
import { INDICATOR } from "./marketText";
import { renderApp } from "../../test/render";
import { server } from "../../test/server";
import { setStudyItems } from "../../test/studyListHandlers";
import { writeAnswers } from "../../test/answersFake";
import { choiceOf, criteriaOf, EMPTY } from "./criteria";

const lastCriteria = () => screenRequests.at(-1);

/** Segura as respostas do rastreador até `release`; depois, a de sempre (o handler de baixo). */
function holdScreen() {
  let release = () => {};
  const gate = new Promise<void>((resolve) => {
    release = resolve;
  });
  server.use(
    http.post("/api/v1/market/screen", async () => {
      await gate;
    }),
  );
  return { release };
}

/** As linhas da tabela do rastreador, pelo ticker. */
async function tickers(): Promise<string[]> {
  const table = await screen.findByRole("table", { name: /Rastreador de/ });
  return within(table)
    .getAllByRole("rowheader")
    .map((cell) => cell.querySelector(".market-asset__symbol")?.textContent ?? "");
}

describe("os critérios", () => {
  it("vão ao servidor em fração e voltam aos campos com vírgula", () => {
    const choice = { ...EMPTY, drafts: { dividend_yield: { min: "6", max: "" }, price_to_book: { min: "", max: "1,5" }, roe: { min: "x", max: "" } } };
    const criteria = criteriaOf("stocks", choice);
    expect(criteria.ranges).toEqual({ dividend_yield: { min: 0.06 }, price_to_book: { max: 1.5 } });
    expect(criteriaOf("funds", { ...choice, includeMissing: ["roe", "vacancy"], excludeRecovery: true }).include_missing).toEqual(["vacancy"]);
    expect(criteriaOf("funds", { ...choice, excludeRecovery: true }).exclude_judicial_recovery).toBe(false);
    const back = choiceOf({ universe: "stocks", ranges: { dividend_yield: { min: 0.06 }, price_to_book: { max: 1.5 }, roe: undefined }, sort: "roe", direction: "desc" });
    expect(back.drafts.dividend_yield).toEqual({ min: "6", max: "" });
    expect(back.drafts.price_to_book).toEqual({ min: "", max: "1,5" });
    expect(back.sort).toBe("roe");
    expect(choiceOf({ universe: "funds" })).toEqual(EMPTY);
  });
});

describe("Rastreador", () => {
  it("abre pela área Mercado com a tabela inteira, sem lista pronta", async () => {
    const { user } = renderApp();
    await user.click(await within(await screen.findByRole("navigation", { name: "Principal" })).findByRole("link", { name: "Mercado" }));
    expect(await screen.findByRole("heading", { name: "Que papéis da B3 passam nos seus critérios?", level: 1 })).toBeInTheDocument();
    expect(window.location.hash).toBe("#/mercado");
    expect(document.title).toBe("Rastreador · Mercado · Prumo");
    expect(within(screen.getByRole("navigation", { name: "Páginas de Mercado" })).getByRole("link", { name: "Rastreador" })).toHaveAttribute("aria-current", "page");
    expect(await tickers()).toEqual(["ALFA4", "BETA3", "DELT3", "FORT3", "GAMA11", "HOLD4", "NOVA3", "RECU3"]);
    expect(screen.getByRole("heading", { name: "8 ações negociadas nos últimos pregões" })).toBeInTheDocument();
    expect(screen.getByText(/Fechamento de 27\/11\/2026/)).toBeInTheDocument();
    expect(lastCriteria()).toMatchObject({ universe: "stocks", sort: "symbol", direction: "asc" });
    // O que falta é "—" com o motivo; a unit não tem P/L pelo preço dela.
    const gama = screen.getByRole("row", { name: /GAMA11/ });
    expect(within(gama).getAllByText(/cesta de ações/)).toHaveLength(3);
    const nova = screen.getByRole("row", { name: /NOVA3/ });
    expect(within(nova).getAllByText(/balanços ainda não lidos/).length).toBeGreaterThan(0);
    expect(document.body.textContent).not.toMatch(/melhor|barat|caro|oportunidade/i);
  });

  it("filtra pelos critérios da pessoa e só põe o sem-dado se ela quiser", async () => {
    const { user } = renderApp("analise/rastreador");
    await tickers();
    await user.type(screen.getByRole("textbox", { name: "DY 12m mínimo (%)" }), "7");
    await waitFor(() => expect(lastCriteria()?.ranges).toEqual({ dividend_yield: { min: 0.07 } }));
    await waitFor(async () => expect(await tickers()).toEqual(["ALFA4", "DELT3", "GAMA11", "HOLD4"]));
    expect(screen.getByRole("heading", { name: "4 de 8 ações passam nos seus critérios" })).toBeInTheDocument();
    const dyField = screen.getByRole("group", { name: "Rendimento de 12 meses (DY)" });
    await user.click(within(dyField).getByRole("checkbox", { name: "Incluir quem não tem o dado" }));
    await waitFor(async () => expect(await tickers()).toContain("NOVA3"));
    // A liquidez mínima é um filtro à vista, em reais.
    await user.type(screen.getByRole("textbox", { name: "Liquidez mínimo (R$)" }), "100000000");
    await waitFor(async () => expect(await tickers()).toEqual(["DELT3", "HOLD4"]));
    // Setor por lista; recuperação judicial por chave.
    await user.selectOptions(screen.getByRole("combobox", { name: "Setor da B3" }), "Financeiro");
    await waitFor(() => expect(lastCriteria()?.sectors).toEqual(["Financeiro"]));
    await user.click(screen.getByRole("button", { name: /Financeiro \(tirar do filtro\)/ }));
    expect(screen.queryByRole("button", { name: /tirar do filtro/ })).not.toBeInTheDocument();
    await user.click(screen.getByRole("checkbox", { name: "Tirar as empresas em recuperação judicial" }));
    await waitFor(() => expect(lastCriteria()?.exclude_judicial_recovery).toBe(true));
    await user.click(screen.getByRole("button", { name: "Limpar os critérios" }));
    await waitFor(async () => expect(await tickers()).toHaveLength(8));
  });

  it("ordena pela coluna escolhida, com o sem-número no fim, e lembra a ordem", async () => {
    const { user } = renderApp("analise/rastreador");
    await tickers();
    // Na ordem padrão, o Ativo é a coluna ativa; as outras não levam `aria-sort`.
    const table = screen.getByRole("table", { name: /Rastreador de/ });
    expect(within(table).getByRole("columnheader", { name: /^Ativo/ })).toHaveAttribute("aria-sort", "ascending");
    expect(table.querySelector("caption")).toHaveTextContent("Ordenada por Ativo, de A a Z. Os cabeçalhos com botão ordenam.");
    const header = screen.getByRole("button", { name: "Ordenar por Preço sobre lucro (P/L)" });
    expect(header.closest("th")).not.toHaveAttribute("aria-sort");
    // Número abre do maior; o sem-número fica no fim nos dois sentidos.
    await user.click(header);
    await waitFor(() => expect(lastCriteria()).toMatchObject({ sort: "price_to_earnings", direction: "desc" }));
    await waitFor(async () => expect((await tickers())[0]).toBe("FORT3"));
    expect((await tickers()).slice(-4).sort()).toEqual(["BETA3", "GAMA11", "NOVA3", "RECU3"]);
    expect(header.closest("th")).toHaveAttribute("aria-sort", "descending");
    await waitFor(() => expect(window.localStorage.getItem("prumo.sort.v1.mercado.rastreador.acoes")).toBe('{"by":"price_to_earnings","dir":"desc"}'));
    expect(screen.getByText("Ordenado por Preço sobre lucro (P/L), maior primeiro.")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Sentido: Maior primeiro" }));
    await waitFor(async () => expect((await tickers()).slice(0, 3)).toEqual(["ALFA4", "HOLD4", "DELT3"]));
    expect(screen.getByRole("button", { name: "Ordenar por Preço sobre lucro (P/L)" }).closest("th")).toHaveAttribute("aria-sort", "ascending");
    // "Limpar os critérios" não mexe na ordem.
    await user.click(screen.getByRole("button", { name: "Limpar os critérios" }));
    expect(screen.getByRole("combobox", { name: "Ordenar por" })).toHaveValue("price_to_earnings");
  });

  it("abre na ordem lembrada e volta ao padrão pelo Ordenar por", async () => {
    window.localStorage.setItem("prumo.sort.v1.mercado.rastreador.acoes", '{"by":"price_to_earnings","dir":"desc"}');
    const { user } = renderApp("analise/rastreador");
    await waitFor(async () => expect((await tickers())[0]).toBe("FORT3"));
    expect(lastCriteria()).toMatchObject({ sort: "price_to_earnings", direction: "desc" });
    await user.selectOptions(screen.getByRole("combobox", { name: "Ordenar por" }), "Ativo (padrão)");
    await waitFor(async () => expect(await tickers()).toEqual(["ALFA4", "BETA3", "DELT3", "FORT3", "GAMA11", "HOLD4", "NOVA3", "RECU3"]));
    await waitFor(() => expect(window.localStorage.getItem("prumo.sort.v1.mercado.rastreador.acoes")).toBeNull());
  });

  it("ordem que falha no servidor: a lista fica, o controle volta e dá para tentar de novo", async () => {
    const { user } = renderApp("analise/rastreador");
    await tickers();
    failMarket(true);
    await user.click(screen.getByRole("button", { name: "Ordenar por Preço sobre lucro (P/L)" }));
    expect(await screen.findByText(/Não deu para ordenar agora/)).toBeInTheDocument();
    expect(await tickers()).toEqual(["ALFA4", "BETA3", "DELT3", "FORT3", "GAMA11", "HOLD4", "NOVA3", "RECU3"]);
    expect(screen.getByRole("combobox", { name: "Ordenar por" })).toHaveValue("symbol");
    expect(window.localStorage.getItem("prumo.sort.v1.mercado.rastreador.acoes")).toBeNull();
    failMarket(false);
    await user.click(screen.getByRole("button", { name: "Tentar de novo" }));
    await waitFor(async () => expect((await tickers())[0]).toBe("FORT3"));
    expect(screen.queryByText(/Não deu para ordenar agora/)).not.toBeInTheDocument();
  });

  it("troca para os FIIs com os critérios deles", async () => {
    const { user } = renderApp("analise/rastreador");
    await tickers();
    await user.click(screen.getByRole("button", { name: "FIIs" }));
    await waitFor(async () => expect(await tickers()).toEqual(["FAKE11", "FOFS11", "HIBR11", "NOVO11", "PAPL11", "TIJO11"]));
    expect(screen.queryByRole("textbox", { name: /P\/L mínimo/ })).not.toBeInTheDocument();
    await user.selectOptions(screen.getByRole("combobox", { name: "Tipo pelo balanço" }), "Tijolo");
    await user.type(screen.getByRole("textbox", { name: "P/VP máximo (×)" }), "0,8");
    await waitFor(async () => expect(await tickers()).toEqual(["TIJO11"]));
    expect(lastCriteria()).toMatchObject({ universe: "funds", sectors: ["Tijolo"], ranges: { price_to_book: { max: 0.8 } } });
    const row = screen.getByRole("row", { name: /TIJO11/ });
    expect(within(row).getByText("0,72×")).toBeInTheDocument();
    expect(within(row).getByText("21,00%")).toBeInTheDocument();
  });

  it("troca para os FIIs e ordena antes de a lista chegar: a ordem vai no pedido dos FIIs e só fica lembrada quando a lista chega", async () => {
    const { user } = renderApp("analise/rastreador");
    await tickers();
    const gate = holdScreen();
    await user.click(screen.getByRole("button", { name: "FIIs" }));
    await user.selectOptions(screen.getByRole("combobox", { name: "Ordenar por" }), INDICATOR.price_to_book.long);
    // A lista na tela ainda é a de antes: nada lembrado, nada anunciado.
    expect(window.localStorage.getItem("prumo.sort.v1.mercado.rastreador.fiis")).toBeNull();
    expect(screen.queryByText(/^Ordenado por/)).not.toBeInTheDocument();
    gate.release();
    await waitFor(() => expect(window.localStorage.getItem("prumo.sort.v1.mercado.rastreador.fiis")).toBe('{"by":"price_to_book","dir":"desc"}'));
    expect(lastCriteria()).toMatchObject({ universe: "funds", sort: "price_to_book", direction: "desc" });
    expect(window.localStorage.getItem("prumo.sort.v1.mercado.rastreador.acoes")).toBeNull();
  });

  it("o filtro guardado dos FIIs, aplicado em Ações, leva a ordem dele e só a lembra quando a lista dos FIIs chega", async () => {
    const { user, client } = renderApp("analise/rastreador");
    await tickers();
    await user.click(screen.getByRole("button", { name: "FIIs" }));
    await waitFor(async () => expect(await tickers()).toContain("TIJO11"));
    const order = () => screen.getByRole("combobox", { name: "Ordenar por" });
    await user.selectOptions(order(), INDICATOR.price_to_book.long);
    await waitFor(() => expect(window.localStorage.getItem("prumo.sort.v1.mercado.rastreador.fiis")).not.toBeNull());
    await user.type(screen.getByRole("textbox", { name: /Guardar os critérios de agora/ }), "Pelo P/VP");
    await user.click(screen.getByRole("button", { name: "Guardar" }));
    const picker = await screen.findByRole("combobox", { name: "Filtros guardados" });
    await waitFor(() => expect(within(picker).getByRole("option", { name: /^Pelo P\/VP/ })).toBeInTheDocument());
    // Os FIIs de volta ao padrão, e a tela em Ações.
    await user.selectOptions(order(), "symbol");
    await waitFor(() => expect(window.localStorage.getItem("prumo.sort.v1.mercado.rastreador.fiis")).toBeNull());
    await user.click(screen.getByRole("button", { name: "Ações" }));
    await waitFor(async () => expect(await tickers()).toContain("ALFA4"));
    // A lista dos FIIs de antes já saiu da memória: a do filtro vai ao servidor.
    client.removeQueries({ predicate: (query) => String(query.queryKey[2]).includes('"universe":"funds"') });
    const gate = holdScreen();
    await user.selectOptions(screen.getByRole("combobox", { name: "Filtros guardados" }), within(picker).getByRole("option", { name: /^Pelo P\/VP/ }));
    expect(window.localStorage.getItem("prumo.sort.v1.mercado.rastreador.fiis")).toBeNull();
    gate.release();
    await waitFor(() => expect(window.localStorage.getItem("prumo.sort.v1.mercado.rastreador.fiis")).toBe('{"by":"price_to_book","dir":"desc"}'));
    expect(lastCriteria()).toMatchObject({ universe: "funds", sort: "price_to_book", direction: "desc" });
  });

  it("guarda, aplica e apaga um filtro com nome", async () => {
    const { user } = renderApp("analise/rastreador");
    await tickers();
    await user.type(screen.getByRole("textbox", { name: "ROE mínimo (%)" }), "15");
    await user.type(screen.getByRole("textbox", { name: /Guardar os critérios de agora/ }), "ROE alto");
    await user.click(screen.getByRole("button", { name: "Guardar" }));
    const picker = await screen.findByRole("combobox", { name: "Filtros guardados" });
    await waitFor(() => expect(within(picker).getByRole("option", { name: "ROE alto (ações, 12 meses)" })).toBeInTheDocument());
    // O mesmo nome de novo: o aviso, em português.
    await user.type(screen.getByRole("textbox", { name: /Guardar os critérios de agora/ }), "ROE alto");
    await user.click(screen.getByRole("button", { name: "Guardar" }));
    expect(await screen.findByText("Já existe um filtro guardado com esse nome. Escolha outro.")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Limpar os critérios" }));
    await user.selectOptions(picker, "ROE alto (ações, 12 meses)");
    expect(screen.getByRole("textbox", { name: "ROE mínimo (%)" })).toHaveValue("15");
    await user.click(screen.getByRole("button", { name: "Apagar “ROE alto”" }));
    await waitFor(() => expect(within(picker).queryByRole("option", { name: "ROE alto (ações, 12 meses)" })).not.toBeInTheDocument());
  });

  it("com o olho fechado, nenhum R$ à vista", async () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    renderApp("analise/rastreador");
    await tickers();
    const row = screen.getByRole("row", { name: /FORT3/ });
    expect(within(row).getAllByText(MASK_BRL).length).toBeGreaterThanOrEqual(3);
    expect(document.body.textContent).not.toContain(formatBRL(42));
  });

  it("diz quando a tabela ainda não foi montada e quando o servidor falha", async () => {
    setMarketUniverse([]);
    const { unmount } = renderApp("analise/rastreador");
    expect(await screen.findByText(/ainda está sendo montada/)).toBeInTheDocument();
    unmount();
    failMarket(true);
    renderApp("analise/rastreador");
    expect(await screen.findByRole("alert")).toBeInTheDocument();
  });
});

/** O "Ordenar por" da tabela de seguidos (a lista de estudo dos EUA, na mesma tela, tem o dela). */
const followsPick = (table: HTMLElement) => within(table.closest(".data-table-block") as HTMLElement).getByRole("combobox", { name: "Ordenar por" });

describe("Seguidos", () => {
  it("mostra preço, dia, DY e P/L ou P/VP, e deixa de seguir", async () => {
    followSymbols(["FORT3", "FAKE11"]);
    const { user } = renderApp("analise/seguidos");
    expect(await screen.findByRole("heading", { name: "Como estão os ativos que você segue?", level: 1 })).toBeInTheDocument();
    expect(await screen.findByText("Você segue 2 ativos: 1 subiu e 1 caiu no pregão de sexta, 27/11.")).toBeInTheDocument();
    const fort = screen.getByRole("row", { name: /FORT3/ });
    expect(fort.textContent).toContain(formatBRL(42));
    expect(within(fort).getByText(/5,00% acima do fechamento de 26\/11/)).toBeInTheDocument();
    expect(within(fort).getByText("P/L")).toBeInTheDocument();
    expect(within(fort).getByText("23,30×")).toBeInTheDocument();
    const fake = screen.getByRole("row", { name: /FAKE11/ });
    expect(within(fake).getByText("P/VP")).toBeInTheDocument();
    expect(within(fake).getByText(/· na carteira/)).toBeInTheDocument();
    // A coluna Questionário: o andamento de quem está fora, e o caminho da aba Nota de quem está na carteira.
    expect(within(fort).getByRole("link", { name: "2 de 8 perguntas respondidas de FORT3" })).toHaveAttribute("href", "#/mercado/ativo/FORT3?secao=seus-criterios");
    expect(within(fort).getByText("nenhuma resposta")).toBeInTheDocument();
    expect(within(fake).getByRole("link", { name: "na carteira: aba Nota de FAKE11" })).toHaveAttribute("href", "#/carteira?ativo=FAKE11&aba=nota");
    // A coluna Nota: o número e as palavras da página do ativo, e até onde pode ir; da carteira, o caminho da aba Nota.
    const fortScore = fort.querySelector('td[data-label="Nota"]');
    expect(fortScore).toHaveTextContent("nota até agora +2");
    expect(fortScore).toHaveTextContent("pode ir de −4 a +8 com as 6 que faltam");
    expect(within(fake).getByRole("link", { name: "ver na aba Nota de FAKE11" })).toHaveAttribute("href", "#/carteira?ativo=FAKE11&aba=nota");
    await user.click(within(fort).getByRole("button", { name: /Deixar de seguir/ }));
    await waitFor(() => expect(screen.queryByRole("row", { name: /FORT3/ })).not.toBeInTheDocument());
  });

  /** O código e o rótulo do preço de cada linha. */
  const priceLabels = () => [...document.querySelectorAll(".market-price__source")].map((label) => {
    const symbol = label.closest("tr")?.querySelector(".market-asset__symbol")?.textContent;
    return `${symbol}: ${label.textContent}`;
  });

  it("com o pregão fechado, o resumo diz o dia e nomeia o parado, e nenhuma linha diz ao vivo", async () => {
    followSymbols(["FORT3", "FAKE11", "HOLD4"]);
    setMovementScenario("sabado");
    server.use(http.get("/api/v1/market/follows", () => HttpResponse.json(followsOn("2026-12-18", { HOLD4: "2026-12-16" }))));
    renderApp("mercado/seguidos");
    expect(await screen.findByText("Você segue 3 ativos: 1 subiu e 1 caiu no pregão de sexta, 18/12. Sem preço de sexta, 18/12: HOLD4.")).toBeInTheDocument();
    expect(priceLabels()).toEqual(["FAKE11: fech. 18/12", "FORT3: fech. 18/12", "HOLD4: fech. 16/12"]);
  });

  it("com o pregão aberto, o verbo é no presente e só o preço de hoje é ao vivo", async () => {
    followSymbols(["FORT3", "FAKE11", "HOLD4"]);
    setMovementScenario("andamento");
    server.use(http.get("/api/v1/market/follows", () => HttpResponse.json(followsOn("2026-12-23", { HOLD4: "2026-12-21" }))));
    renderApp("mercado/seguidos");
    expect(await screen.findByText("Você segue 3 ativos: 1 sobe e 1 cai hoje. Sem preço de hoje: HOLD4.")).toBeInTheDocument();
    expect(priceLabels()).toEqual(["FAKE11: ao vivo", "FORT3: ao vivo", "HOLD4: fech. 21/12"]);
  });

  it("com o relógio fora do ar, a data vai inteira no resumo e o preço não diz se fechou", async () => {
    followSymbols(["FORT3"]);
    failMovement({ portfolio: true });
    renderApp("mercado/seguidos");
    expect(await screen.findByText("Você segue 1 ativo: 1 subiu no pregão de sexta, 27/11/2026.")).toBeInTheDocument();
    expect(priceLabels()).toEqual(["FORT3: preço de 27/11"]);
  });

  it("ordena pela coluna: número abre do maior, o segundo clique inverte, e não há terceiro estado", async () => {
    followSymbols(["FORT3", "ALFA4", "DELT3", "HOLD4", "RECU3"]);
    const { user } = renderApp("analise/seguidos");
    const table = await screen.findByRole("table", { name: /^Ativos seguidos/ });
    const symbols = () => within(table).getAllByRole("rowheader").map((cell) => /[A-Z]{4}\d{1,2}/.exec(cell.textContent ?? "")?.[0]);
    expect(symbols()).toEqual(["ALFA4", "DELT3", "FORT3", "HOLD4", "RECU3"]);
    expect(within(table).getByRole("columnheader", { name: /^Ativo/ })).toHaveAttribute("aria-sort", "ascending");
    expect(table.querySelector("caption")).toHaveTextContent(/Ordenada por Ativo, de A a Z\. Os cabeçalhos com botão ordenam\.$/);
    // Ao abrir, a região de status não diz nada.
    expect(screen.queryByText(/^Ordenado por/)).not.toBeInTheDocument();

    const price = within(table).getByRole("button", { name: "Preço" });
    await user.click(price);
    expect(price).toHaveFocus();
    expect(table.querySelectorAll("th[aria-sort]")).toHaveLength(1);
    expect(within(table).getByRole("columnheader", { name: /^Preço/ })).toHaveAttribute("aria-sort", "descending");
    expect(price.querySelector(".sort-head__arrow")).toHaveAttribute("data-dir", "desc");
    expect(symbols()).toEqual(["FORT3", "DELT3", "ALFA4", "HOLD4", "RECU3"]);
    expect(followsPick(table)).toHaveValue("price");
    expect(screen.getByRole("button", { name: "Sentido: Maior primeiro" })).toBeInTheDocument();
    expect(screen.getByText("Ordenado por Preço, maior primeiro.")).toBeInTheDocument();
    expect(table.querySelector("caption")).toHaveTextContent(/Ordenada por Preço, maior primeiro\. Os cabeçalhos com botão ordenam\.$/);

    await user.click(price);
    expect(within(table).getByRole("columnheader", { name: /^Preço/ })).toHaveAttribute("aria-sort", "ascending");
    expect(price.querySelector(".sort-head__arrow")).toHaveAttribute("data-dir", "asc");
    expect(symbols()).toEqual(["RECU3", "HOLD4", "ALFA4", "DELT3", "FORT3"]);
    expect(screen.getByRole("button", { name: "Sentido: Menor primeiro" })).toBeInTheDocument();
    await user.click(price);
    expect(within(table).getByRole("columnheader", { name: /^Preço/ })).toHaveAttribute("aria-sort", "descending");
    expect(window.localStorage.getItem("prumo.sort.v1.mercado.seguidos")).toBe('{"by":"price","dir":"desc"}');

    // Ordenar não numera, não destaca a primeira e não julga.
    const bar = followsPick(table).closest(".sort-bar");
    expect(bar?.textContent).not.toMatch(/melhor|pior|1º/i);
    expect(table.querySelector("tbody tr:first-child")?.className ?? "").not.toMatch(/first|top|highlight/);
  });

  it("a coluna Nota diz a nota completa com o nome, explica no ⓘ e ordena pela nota", async () => {
    followSymbols(["FORT3", "ALFA4", "DELT3"]);
    const study = { market: "b3" as const, assetClass: "br_stocks" as const, followed: true, held: false, assetId: null };
    const meta = { origin: "app" as const, action: "answer" as const, clientName: null, note: null };
    const rest = ["q-s3", "q-s4", "q-s5", "q-s6", "q-s7", "q-s8"];
    // ALFA4 com todas respondidas (8 sins: +8); DELT3 com quatro nãos (2 sins − 4 nãos: −2, faltam 2).
    writeAnswers({ ...study, symbol: "ALFA4" }, rest.map((questionId) => ({ questionId, answer: true })), meta);
    writeAnswers({ ...study, symbol: "DELT3" }, rest.slice(2).map((questionId) => ({ questionId, answer: false })), meta);
    const { user } = renderApp("analise/seguidos");
    const table = await screen.findByRole("table", { name: /^Ativos seguidos/ });
    const scoreOf = (symbol: string) => within(table).getByRole("row", { name: new RegExp(symbol) }).querySelector('td[data-label="Nota"]');
    expect(scoreOf("ALFA4")).toHaveTextContent(/^nota completa \+8$/);
    expect(scoreOf("DELT3")).toHaveTextContent("nota até agora −2");
    expect(scoreOf("DELT3")).toHaveTextContent("pode ir de −4 a 0 com as 2 que faltam");
    expect(scoreOf("FORT3")).toHaveTextContent("nota até agora +2");

    // O ⓘ do cabeçalho diz de onde vem o número.
    await user.click(within(table).getByRole("button", { name: "Sobre a nota do questionário" }));
    expect(await screen.findByText(/os sins menos os nãos das perguntas respondidas/)).toBeInTheDocument();

    const symbols = () => within(table).getAllByRole("rowheader").map((cell) => /[A-Z]{4}\d{1,2}/.exec(cell.textContent ?? "")?.[0]);
    const score = within(table).getByRole("button", { name: "Nota" });
    await user.click(score);
    expect(within(table).getByRole("columnheader", { name: /^Nota/ })).toHaveAttribute("aria-sort", "descending");
    expect(symbols()).toEqual(["ALFA4", "FORT3", "DELT3"]);
    await user.click(score);
    expect(symbols()).toEqual(["DELT3", "FORT3", "ALFA4"]);
  });

  it("ordenando por uma coluna só das telas largas, a célula aparece na linha empilhada", async () => {
    followSymbols(["FORT3", "ALFA4"]);
    const { user } = renderApp("analise/seguidos");
    const table = await screen.findByRole("table", { name: /^Ativos seguidos/ });
    const liquidityCells = () => [...table.querySelectorAll("tbody td")].filter((cell) => cell.getAttribute("data-label") === "Liquidez");
    expect(liquidityCells().every((cell) => cell.classList.contains("is-wide-only"))).toBe(true);
    await user.selectOptions(followsPick(table), INDICATOR.liquidity.long);
    expect(liquidityCells().length).toBeGreaterThan(0);
    expect(liquidityCells().every((cell) => !cell.classList.contains("is-wide-only") && cell.classList.contains("is-sorted"))).toBe(true);
  });

  it("com um ativo só, nada ordena: nem seta nem Ordenar por", async () => {
    followSymbols(["FORT3"]);
    // A lista de estudo dos EUA, na mesma tela, tem o "Ordenar por" dela: vazia, a tela não tem nenhum.
    setStudyItems([]);
    renderApp("analise/seguidos");
    const table = await screen.findByRole("table", { name: /^Ativos seguidos/ });
    expect(within(table).queryByRole("button", { name: "Preço" })).not.toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: "Ordenar por" })).not.toBeInTheDocument();
    expect(table.querySelectorAll("th[aria-sort]")).toHaveLength(0);
  });

  it("com o olho fechado, o preço é máscara", async () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    followSymbols(["FORT3"]);
    renderApp("analise/seguidos");
    const fort = await screen.findByRole("row", { name: /FORT3/ });
    expect(within(fort).getAllByText(MASK_BRL).length).toBeGreaterThanOrEqual(1);
    expect(document.body.textContent).not.toContain(formatBRL(42));
  });

  it("sem nenhum, diz como seguir", async () => {
    renderApp("analise/seguidos");
    expect(await screen.findByText(/ainda não segue nenhum ativo/)).toBeInTheDocument();
    expect(screen.getByText(/Nenhum ativo seguido/)).toBeInTheDocument();
  });

  it("segue pela busca, e recusa o que não é da B3", async () => {
    server.use(
      http.get("/api/v1/symbols", ({ request }) => {
        const query = new URL(request.url).searchParams.get("query") ?? "";
        return HttpResponse.json(
          query.startsWith("AAP")
            ? [{ symbol: "AAPL", display_name: "Apple", exchange: "NMS", suggested_class: "intl_stocks", listed_on_b3: false, treasury: false }]
            : [{ symbol: "ALFA4", display_name: "Alfa Energia", exchange: "SAO", suggested_class: "br_stocks", listed_on_b3: true, treasury: false }],
        );
      }),
    );
    const { user } = renderApp("analise/seguidos");
    const search = await screen.findByRole("combobox", { name: "Seguir um ativo da B3" });
    await user.type(search, "AAP");
    await user.click(await screen.findByRole("option", { name: /AAPL/ }));
    expect(await screen.findByText("Dá para seguir ações e FIIs da B3.")).toBeInTheDocument();
    await user.type(search, "ALF");
    await user.click(await screen.findByRole("option", { name: /ALFA4/ }));
    expect(await screen.findByText("ALFA4 entrou nos seguidos.")).toBeInTheDocument();
    expect(await screen.findByRole("row", { name: /ALFA4/ })).toBeInTheDocument();
  });
});

describe("Página de um ativo do mercado", () => {
  it("abre pelo rastreador, com o preço, os indicadores e os fundamentos pelo símbolo", async () => {
    const { user } = renderApp("analise/rastreador");
    await tickers();
    await user.click(screen.getByRole("link", { name: "FORT3" }));
    expect(await screen.findByRole("heading", { name: "FORT3 · FORTE INDÚSTRIA", level: 1 })).toBeInTheDocument();
    expect(window.location.hash).toBe("#/mercado/ativo/FORT3");
    expect(within(screen.getByRole("navigation", { name: "Páginas de Mercado" })).getByRole("link", { name: "Página do ativo" })).toHaveAttribute("aria-current", "page");
    expect(document.body.textContent).toContain(`FORT3 está a ${formatBRL(42)} (fechamento de 27/11/2026), +5,00% sobre o fechamento de 26/11/2026.`);
    const indicators = screen.getByRole("region", { name: "Indicadores" });
    expect(within(indicators).getByText("Preço sobre lucro (P/L)")).toBeInTheDocument();
    expect(within(indicators).getByText("23,30×")).toBeInTheDocument();
    // A seção da folha, montada pelo símbolo (o servidor falso ainda não tem os balanços).
    expect(await screen.findByRole("region", { name: "Fundamentos" })).toBeInTheDocument();
    expect(await screen.findByText(/Buscando os dados na CVM/)).toBeInTheDocument();
    // Referência de preço entra (pública, dentro e fora da carteira); conselho, nunca: fora o aviso fixo,
    // nenhum "comprar", "barato" ou "caro" no painel.
    const references = await screen.findByRole("region", { name: /^FORT3 está/ });
    const note = within(references).getByRole("note").textContent ?? "";
    expect((references.textContent ?? "").replace(note, "")).not.toMatch(/comprar|barat|caro|desconto|oportunidade|upside|preço justo|margem de segurança/i);
    expect(screen.getByRole("link", { name: "Comparar" })).toHaveAttribute("href", "#/mercado/comparar?ativos=FORT3");
  });

  it("segue e deixa de seguir pelo botão", async () => {
    const { user } = renderApp("analise/ativo/ALFA4");
    const follow = await screen.findByRole("button", { name: "Seguir" });
    await user.click(follow);
    expect(await screen.findByRole("button", { name: "Seguindo" })).toHaveAttribute("aria-pressed", "true");
    await user.click(screen.getByRole("button", { name: "Seguindo" }));
    expect(await screen.findByRole("button", { name: "Seguir" })).toBeInTheDocument();
  });

  it("adiciona à carteira pelo cadastro que existe, com o ticker escrito", async () => {
    const { user } = renderApp("analise/ativo/ALFA4");
    await user.click(await screen.findByRole("button", { name: "Adicionar à carteira" }));
    const dialog = await screen.findByRole("dialog", { name: "Novo ativo" });
    expect(within(dialog).getByRole("combobox", { name: "Ticker ou nome" })).toHaveValue("ALFA4");
  });

  it("um FII da carteira mostra o link da carteira e o P/VP", async () => {
    renderApp("analise/ativo/fake11");
    expect(await screen.findByRole("heading", { name: "FAKE11 · FII FAKE LOGÍSTICA", level: 1 })).toBeInTheDocument();
    // Abre a folha dele, não a lista inteira.
    expect(screen.getByRole("link", { name: "Na sua carteira" })).toHaveAttribute("href", "#/carteira?ativo=FAKE11");
    expect(screen.getAllByText("0,95×").length).toBeGreaterThan(0);
    // O tipo pelo balanço e o segmento declarado saíram dos indicadores para "O fundo".
    const fund = await screen.findByRole("region", { name: "O fundo" });
    expect(await within(fund).findByText("Tijolo pelo balanço · Segmento declarado: Logística")).toBeInTheDocument();
    // As seções da folha que servem a qualquer ativo, montadas pelo símbolo.
    expect(await screen.findByRole("region", { name: "Meses em que costuma pagar" })).toBeInTheDocument();
    expect(await screen.findByRole("region", { name: "Notícias" })).toBeInTheDocument();
    expect(await screen.findByRole("region", { name: "Número mágico" })).toBeInTheDocument();
  });

  it("uma ação mostra os meses em que costuma pagar e as notícias, sem número mágico", async () => {
    renderApp("analise/ativo/ALFA4");
    expect(await screen.findByRole("region", { name: "Meses em que costuma pagar" })).toBeInTheDocument();
    expect(await screen.findByRole("region", { name: "Notícias" })).toBeInTheDocument();
    expect(screen.queryByRole("region", { name: "Número mágico" })).not.toBeInTheDocument();
  });

  it("uma ação de fora da carteira mostra o histórico ano a ano e, se for holding, o desconto", async () => {
    setFundamentalsHistory("ALFA4", { symbol: "ALFA4", kind: "company", company: sampleCompanyHistory(), fund: null, reason: null });
    setHoldingView("ALFA4", { symbol: "ALFA4", kind: "holding", holding: sampleHoldingDiscount(), reason: null });
    renderApp("analise/ativo/ALFA4");
    const history = await screen.findByRole("region", { name: "O lucro cresceu em cada um dos últimos 4 anos" });
    expect(within(history).getByRole("table", { name: "Indicadores de ALFA4 por ano" })).toBeInTheDocument();
    expect(await screen.findByRole("region", { name: "A holding vale 20,0% menos que as participações listadas" })).toBeInTheDocument();
  });

  it("um FII de fora da carteira mostra o histórico por ano e nenhum desconto de holding", async () => {
    renderApp("analise/ativo/fake11");
    expect(await screen.findByText("A CVM ainda não tem um ano fechado deste ativo.")).toBeInTheDocument();
    expect(screen.queryByRole("region", { name: /holding/ })).not.toBeInTheDocument();
  });

  it("um ticker fora do universo diz o que cobre, e a busca abre outro", async () => {
    server.use(
      http.get("/api/v1/symbols", ({ request }) => {
        const query = new URL(request.url).searchParams.get("query") ?? "";
        return HttpResponse.json(
          query.startsWith("BTC")
            ? [{ symbol: "BTC", display_name: "Bitcoin", exchange: "CCC", suggested_class: "crypto", listed_on_b3: false, treasury: false }]
            : [{ symbol: "TIJO11", display_name: "Tijolo Lajes", exchange: "SAO", suggested_class: "br_reits", listed_on_b3: true, treasury: false }],
        );
      }),
    );
    const { user } = renderApp("analise/ativo/NADA3");
    expect(await screen.findByRole("heading", { name: "Não encontrei NADA3 entre as ações e FIIs da B3" })).toBeInTheDocument();
    const search = screen.getByRole("combobox", { name: "Abrir um ativo da B3 ou dos EUA" });
    await user.type(search, "BTC");
    await user.click(await screen.findByRole("option", { name: /BTC/ }));
    expect(await screen.findByText("A página cobre ações e FIIs da B3 e ações e REITs dos EUA.")).toBeInTheDocument();
    await user.type(search, "TIJ");
    await user.click(await screen.findByRole("option", { name: /TIJO11/ }));
    expect(await screen.findByRole("heading", { name: "TIJO11 · FII TIJOLO LAJES", level: 1 })).toBeInTheDocument();
    expect(window.location.hash).toBe("#/mercado/ativo/TIJO11");
  });

  it("com o olho fechado, o preço e o resumo escondem o R$", async () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    renderApp("analise/ativo/FORT3");
    await screen.findByRole("heading", { name: "FORT3 · FORTE INDÚSTRIA", level: 1 });
    expect(document.body.textContent).toContain(`FORT3 está a ${MASK_BRL} (fechamento de 27/11/2026), +5,00% sobre o fechamento de 26/11/2026.`);
    expect(document.body.textContent).not.toContain(formatBRL(42));
  });
});
