import { screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { beforeEach, describe, expect, it } from "vitest";
import type { SymbolSuggestion } from "../../api/types";
import { HIDE_VALUES_KEY } from "../../lib/privacy";
import { marketSuggestions, sampleUniverse, savedScreens, screenRequests, setHistoryPending, setIndexDown, setMarketUniverse } from "../../test/marketHandlers";
import { renderApp } from "../../test/render";
import { server } from "../../test/server";
import { LIMIT_NOTICE, NOT_A_REFERENCE, referencesStoreId } from "./returnsText";

/*
 * O retorno no período no Rastreador (spec do designer, § 10): período,
 * referências, colunas, faixas, ordem, filtros guardados e as recusas do
 * servidor. O mercado falso (test/marketHandlers) tem os números inventados.
 */

const STOCKS_STORAGE_ID = referencesStoreId("stocks");
const FUNDS_STORAGE_ID = referencesStoreId("funds");
const PERIOD_STORAGE_ID = "prumo.view.mercado.rastreador.periodo";
const SORT_STORAGE_ID = "prumo.sort.v1.mercado.rastreador.acoes";

const lastCriteria = () => screenRequests.at(-1);

/** A busca de ticker com os papéis do mercado falso e os dois ETFs. */
function searchMarket() {
  server.use(http.get("/api/v1/symbols", ({ request }) => HttpResponse.json(marketSuggestions(new URL(request.url).searchParams.get("query") ?? ""))));
}

/** A busca de ticker com uma lista fixa (BDR, EUA, cripto). */
function searchReturns(list: SymbolSuggestion[]) {
  server.use(http.get("/api/v1/symbols", () => HttpResponse.json(list)));
}

async function table() {
  return screen.findByRole("table", { name: /Rastreador de/ });
}

/** A tabela já com as referências que se espera no pedido (a resposta delas chegou). */
async function settled(match: Record<string, unknown>) {
  await waitFor(() => expect(lastCriteria()).toMatchObject(match));
  await waitFor(() => expect(document.querySelector(".data-table.is-refreshing")).toBeNull());
}

/** Uma ficha de referência (o SMLL do texto de ajuda também é um botão: o do glossário). */
const chip = (name: string | RegExp) => within(document.querySelector(".market-returns__chips") as HTMLElement).getByRole("button", { name });
const search = () => screen.getByRole("combobox", { name: "Outro ativo da B3" });
const notice = () => document.querySelector(".market-returns__notice") as HTMLElement;
const subtitle = () => document.body.textContent ?? "";

/** O texto dos cabeçalhos, na ordem. */
async function headers(): Promise<string[]> {
  return within(await table())
    .getAllByRole("columnheader")
    .map((cell) => cell.textContent ?? "");
}

/** A linha de um papel, pelo ticker do cabeçalho da linha (o "Contra FORT3" do cabeçalho não conta). */
async function rowOf(symbol: string): Promise<HTMLElement> {
  const grid = await table();
  const head = within(grid)
    .getAllByRole("rowheader")
    .find((one) => one.querySelector(".market-asset__symbol")?.textContent === symbol);
  return head?.closest("tr") as HTMLElement;
}

/** A célula de uma coluna numa linha, pela posição do cabeçalho. */
async function cell(symbol: string, header: RegExp): Promise<HTMLElement> {
  const index = within(await table())
    .getAllByRole("columnheader")
    .findIndex((one) => header.test(one.textContent ?? ""));
  return (await rowOf(symbol)).querySelectorAll("th, td")[index] as HTMLElement;
}

async function addTicker(user: ReturnType<typeof renderApp>["user"], query: string, option: RegExp) {
  await user.type(search(), query);
  // As sugestões da busca (o "Ordenar por" também tem opções).
  await user.click(await within(await screen.findByRole("listbox", { name: "Sugestões" })).findByRole("option", { name: option }));
}

beforeEach(() => searchMarket());

describe("Rastreador: o período e a referência", () => {
  it("abre em 12 meses com a referência padrão de cada tabela, sem benchmark nem beat (1, 2)", async () => {
    const { user } = renderApp("mercado/rastreador");
    await table();
    expect(screen.getByRole("button", { name: "12 meses" })).toHaveAttribute("aria-pressed", "true");
    expect(chip("Ibovespa · padrão")).toHaveAttribute("aria-pressed", "true");
    const first = lastCriteria();
    expect(first).toMatchObject({ period: "12m" });
    expect(first).not.toHaveProperty("benchmark");
    expect(first).not.toHaveProperty("beat");
    const stocks = await headers();
    expect(stocks.slice(0, 6)).toEqual(["Ativo · Selo", "Preço", "Valorização", "Retorno total", "Contra o Ibovespa", "Liquidez"]);
    expect(stocks[6]).toMatch(/^P\/L/);
    expect(stocks.at(-1)).toMatch(/^Seus critérios/);

    await user.click(screen.getByRole("button", { name: "FIIs" }));
    await settled({ universe: "funds" });
    expect(chip("IFIX · padrão")).toHaveAttribute("aria-pressed", "true");
    expect(lastCriteria()).not.toHaveProperty("benchmark");
    const funds = await headers();
    expect(funds.slice(0, 7)).toEqual(["Ativo · Selo", "Tipo", "Segmento", "Preço", "Valorização", "Retorno total", "Contra o IFIX"]);
  });

  it("escreve % e p.p. com sinal e o menos tipográfico, sem cor de bom ou ruim (3)", async () => {
    renderApp("mercado/rastreador");
    expect((await cell("ALFA4", /^Valorização/)).textContent).toBe("+12,34%");
    expect((await cell("BETA3", /^Valorização/)).textContent).toBe("−48,12%");
    expect((await cell("HOLD4", /^Contra/)).textContent).toBe("+4,21 p.p.");
    expect((await cell("DELT3", /^Contra/)).textContent).toContain("0,00 p.p.");
    for (const header of [/^Valorização/, /^Retorno total/, /^Contra/]) {
      for (const symbol of ["ALFA4", "BETA3", "HOLD4"]) {
        const one = await cell(symbol, header);
        expect(one.outerHTML, `${symbol} ${header}`).not.toMatch(/tone|is-up|is-down|gain|loss|positive|negative/);
      }
    }
  });

  it("No ano vai na hora; a janela e o subtítulo mudam quando a tabela chega, e o status fala uma vez (4, 36)", async () => {
    const { user } = renderApp("mercado/rastreador");
    await table();
    const status = document.querySelector(".market-returns output.sr-only") as HTMLElement;
    // Ao abrir a tela, a região não fala.
    expect(status).toBeEmptyDOMElement();
    const dates = document.querySelector(".market-returns__window") as HTMLElement;
    expect(dates).toHaveTextContent("de 27/11/2025 (a data-base) a 27/11/2026");
    await user.click(screen.getByRole("button", { name: "No ano" }));
    expect(lastCriteria()).toMatchObject({ period: "ytd" });
    await waitFor(() => expect(status).toHaveTextContent("Retorno no ano, de 30/12/2025 a 27/11/2026."));
    expect(document.querySelector(".market-returns__window")).toHaveTextContent("de 30/12/2025 (a data-base) a 27/11/2026");
    expect(subtitle()).toContain("Retorno no ano, de 30/12/2025 a 27/11/2026; Ibovespa no período: +18,40%.");
    expect(window.localStorage.getItem(PERIOD_STORAGE_ID)).toBe("ytd");
  });

  it("lembra o período nas duas tabelas ao recarregar (5)", async () => {
    window.localStorage.setItem(PERIOD_STORAGE_ID, "ytd");
    const { user } = renderApp("mercado/rastreador");
    await table();
    expect(screen.getByRole("button", { name: "No ano" })).toHaveAttribute("aria-pressed", "true");
    expect(lastCriteria()).toMatchObject({ period: "ytd" });
    await user.click(screen.getByRole("button", { name: "FIIs" }));
    await settled({ universe: "funds", period: "ytd" });
    expect(screen.getByRole("button", { name: "No ano" })).toHaveAttribute("aria-pressed", "true");
  });

  it("várias referências vão em beat; a coluna usa a maior e a faixa troca de ajuda (6)", async () => {
    const { user } = renderApp("mercado/rastreador");
    await table();
    expect(screen.getByText("Mínimo 0: acima do Ibovespa ou empatado; máximo 0: abaixo ou empatado.")).toBeInTheDocument();
    await user.click(chip("CDI"));
    await settled({ beat: ["IBOV", "CDI"] });
    expect(chip("CDI")).toHaveAttribute("aria-pressed", "true");
    const excessHeader = (await headers()).find((text) => text.startsWith("Contra"));
    expect(excessHeader).toBe("Contra o Ibovespa a maior de 2");
    expect(subtitle()).toContain("no período, Ibovespa +22,10% (a maior) e CDI +14,35%.");
    expect(screen.getByText("Mínimo 0: acima de todas ou empatado com a maior; máximo 0: abaixo da maior ou empatado.")).toBeInTheDocument();
    expect(window.localStorage.getItem(STOCKS_STORAGE_ID)).toBe('["IBOV","CDI"]');
  });

  it("tirar a padrão deixa a outra sozinha; Voltar ao padrão apaga a lembrança (7)", async () => {
    window.localStorage.setItem(STOCKS_STORAGE_ID, '["IBOV","CDI"]');
    const { user } = renderApp("mercado/rastreador");
    await settled({ beat: ["IBOV", "CDI"] });
    await user.click(chip("Ibovespa · padrão"));
    await settled({ benchmark: "CDI" });
    expect((await headers()).find((text) => text.startsWith("Contra"))).toBe("Contra o CDI");
    await user.click(screen.getByRole("button", { name: "Voltar ao padrão (Ibovespa)" }));
    await waitFor(() => expect(lastCriteria()).not.toHaveProperty("benchmark"));
    await waitFor(() => expect(window.localStorage.getItem(STOCKS_STORAGE_ID)).toBeNull());
    expect(chip("Ibovespa · padrão")).toHaveAttribute("aria-pressed", "true");
    expect(screen.queryByRole("button", { name: "Voltar ao padrão (Ibovespa)" })).not.toBeInTheDocument();
  });

  it("a única referência não sai: a ficha fica pressionada e focada, com a frase (8)", async () => {
    const { user } = renderApp("mercado/rastreador");
    await table();
    const before = screenRequests.length;
    const only = chip("Ibovespa · padrão");
    await user.click(only);
    expect(only).toHaveAttribute("aria-pressed", "true");
    expect(only).toHaveFocus();
    expect(notice()).toHaveTextContent("Fica pelo menos uma referência: escolha outra antes de tirar o Ibovespa.");
    expect(screenRequests.length).toBe(before);
  });

  it("com seis, as soltas e a busca ficam desligadas; tirar uma libera tudo (9)", async () => {
    window.localStorage.setItem(STOCKS_STORAGE_ID, '["IBOV","IBXX","SMLL","IDIV","CDI","FORT3"]');
    const { user } = renderApp("mercado/rastreador");
    await settled({ beat: ["IBOV", "IBXX", "SMLL", "IDIV", "CDI", "FORT3"] });
    expect(chip("IFIX")).toBeDisabled();
    expect(search()).toBeDisabled();
    expect(notice()).toHaveTextContent(LIMIT_NOTICE);
    await user.click(chip("CDI"));
    expect(chip("IFIX")).toBeEnabled();
    expect(search()).toBeEnabled();
    expect(notice()).toBeEmptyDOMElement();
  });

  it("um papel da busca vira ficha, marca a linha e, sozinho, dá 0,00 p.p. nele mesmo (10)", async () => {
    const { user } = renderApp("mercado/rastreador");
    await table();
    await addTicker(user, "FORT", /FORT3/);
    expect(chip("FORT3 (tirar da comparação)")).toBeInTheDocument();
    expect(search()).toHaveValue("");
    await settled({ beat: ["IBOV", "FORT3"] });
    expect((await rowOf("FORT3")).textContent).toContain(" · referência");
    await user.click(chip("Ibovespa · padrão"));
    await settled({ benchmark: "FORT3" });
    expect((await cell("FORT3", /^Contra/)).textContent).toBe("0,00 p.p.");
    expect((await headers()).find((text) => text.startsWith("Contra"))).toBe("Contra FORT3");
  });

  it("vale ETF da B3; BDR, EUA e cripto não; o repetido diz que já está (11)", async () => {
    const { user } = renderApp("mercado/rastreador");
    await table();
    const before = screenRequests.length;
    const offers: SymbolSuggestion[] = [
      { symbol: "AAPL34", display_name: "APPLE DRN", exchange: "SAO", suggested_class: "intl_stocks", listed_on_b3: true, treasury: false },
      { symbol: "AAPL", display_name: "Apple Inc.", exchange: "NMS", suggested_class: "intl_stocks", listed_on_b3: false, treasury: false },
      { symbol: "BTC", display_name: "Bitcoin", exchange: "CCC", suggested_class: "crypto", listed_on_b3: false, treasury: false },
    ];
    searchReturns(offers);
    for (const pick of [/AAPL34/, /^AAPL\b(?!34)/, /BTC/]) {
      await addTicker(user, "AA", pick);
      expect(notice()).toHaveTextContent(NOT_A_REFERENCE);
    }
    expect(screenRequests.length).toBe(before);
    searchMarket();
    await user.clear(search());
    await addTicker(user, "IVVB", /IVVB11/);
    await settled({ beat: ["IBOV", "IVVB11"] });
    await addTicker(user, "IVVB", /IVVB11/);
    expect(notice()).toHaveTextContent("IVVB11 já está na comparação.");
  });

  it("tirar um papel leva o foco ao seguinte ou à busca (12)", async () => {
    window.localStorage.setItem(STOCKS_STORAGE_ID, '["IBOV","FORT3","BOVA11"]');
    const { user } = renderApp("mercado/rastreador");
    await settled({ beat: ["IBOV", "FORT3", "BOVA11"] });
    await user.click(chip("FORT3 (tirar da comparação)"));
    expect(chip("BOVA11 (tirar da comparação)")).toHaveFocus();
    await user.click(chip("BOVA11 (tirar da comparação)"));
    expect(search()).toHaveFocus();
  });
});

describe("Rastreador: quando a comparação não vale", () => {
  it("o papel sem retorno não vira ficha; a tabela de antes fica e nada é gravado (13)", async () => {
    const { user } = renderApp("mercado/rastreador");
    await table();
    await addTicker(user, "NOVA", /NOVA3/);
    expect(await screen.findByText(/NOVA3 não tem retorno em 12 meses/)).toHaveTextContent(
      "NOVA3 não tem retorno em 12 meses: sem pregão até a data-base, começou a ser negociado depois dela. A comparação continua com o Ibovespa.",
    );
    expect(screen.queryByRole("button", { name: "NOVA3 (tirar da comparação)" })).not.toBeInTheDocument();
    expect(await table()).toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(window.localStorage.getItem(STOCKS_STORAGE_ID)).toBeNull();
  });

  it("o índice sem número volta a solto, com a frase do índice (14)", async () => {
    setIndexDown("SMLL", true);
    const { user } = renderApp("mercado/rastreador");
    await table();
    await user.click(chip("SMLL"));
    expect(await screen.findByText(/O SMLL está sem número/)).toHaveTextContent(
      "O SMLL está sem número em 12 meses por enquanto: a leitura do índice na B3 ainda não terminou ou falhou. A comparação continua com o Ibovespa.",
    );
    expect(chip("SMLL")).toHaveAttribute("aria-pressed", "false");
  });

  it("a comparação lembrada que não vale volta ao padrão e é apagada (15)", async () => {
    window.localStorage.setItem(STOCKS_STORAGE_ID, '["IBOV","NOVA3"]');
    renderApp("mercado/rastreador");
    expect(await screen.findByText(/A comparação lembrada/)).toHaveTextContent(
      "A comparação lembrada (com NOVA3) não vale agora: sem pregão até a data-base, começou a ser negociado depois dela. Voltou ao padrão, o Ibovespa.",
    );
    await waitFor(() => expect(lastCriteria()).not.toHaveProperty("beat"));
    expect(window.localStorage.getItem(STOCKS_STORAGE_ID)).toBeNull();
    expect(chip("Ibovespa · padrão")).toHaveAttribute("aria-pressed", "true");
  });

  it("o filtro guardado pelo MCP com outro nome do índice vira a ficha do índice, não um ticker", async () => {
    savedScreens([{ id: "s-mcp", name: "Pelo assistente", criteria: { universe: "stocks", benchmark: "IBrX" }, created_at: "2026-11-30T12:00:00Z" }]);
    const { user } = renderApp("mercado/rastreador");
    const picker = await screen.findByRole("combobox", { name: "Filtros guardados" });
    await user.selectOptions(picker, await within(picker).findByRole("option", { name: "Pelo assistente (ações)" }));
    await settled({ benchmark: "IBXX" });
    expect(chip("IBrX 100")).toHaveAttribute("aria-pressed", "true");
    expect(screen.queryByRole("button", { name: "IBRX (tirar da comparação)" })).not.toBeInTheDocument();
    // Tocar no Ibovespa junta as duas sem repetir o índice (o servidor recusaria).
    await user.click(chip("Ibovespa · padrão"));
    await settled({ beat: ["IBOV", "IBXX"] });
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("um dado inválido na comparação volta ao que a tabela mostra, com a frase, sem prender os controles", async () => {
    server.use(
      http.post("/api/v1/market/screen", async ({ request }) => {
        const body = (await request.clone().json()) as { criteria: { beat?: string[] } };
        if (!body.criteria.beat?.includes("CDI")) return undefined;
        return HttpResponse.json(
          { type: "urn:prumo:error:validation_failed", title: "Dados invalidos", status: 422, code: "validation_failed", detail: "benchmark repetido em beat: CDI" },
          { status: 422, headers: { "Content-Type": "application/problem+json" } },
        );
      }),
    );
    const { user } = renderApp("mercado/rastreador");
    await table();
    await user.click(chip("CDI"));
    expect(await screen.findByText(/Não deu para comparar com essa escolha agora/)).toHaveTextContent(
      "Não deu para comparar com essa escolha agora. A comparação continua com o Ibovespa.",
    );
    expect(chip("CDI")).toHaveAttribute("aria-pressed", "false");
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(window.localStorage.getItem(STOCKS_STORAGE_ID)).toBeNull();
    // Os controles seguem vivos: outra escolha vai ao servidor e chega.
    await user.click(chip("SMLL"));
    await settled({ beat: ["IBOV", "SMLL"] });
    expect(chip("SMLL")).toHaveAttribute("aria-pressed", "true");
  });

  it("a padrão sem número não derruba a tabela: Contra em — com o motivo (16)", async () => {
    setIndexDown("IBOV", true);
    renderApp("mercado/rastreador");
    const excessCell = await cell("FORT3", /^Contra/);
    expect(excessCell.textContent).toContain("—");
    expect(within(excessCell).getAllByText(/a referência está sem número no período/).length).toBeGreaterThan(0);
    expect(subtitle()).toContain("Ibovespa sem número no período: a leitura do índice ainda não terminou.");
    expect(subtitle()).not.toMatch(/Dos 8 papéis/);
  });
});

describe("Rastreador: faixas e ordem do retorno", () => {
  it("as faixas vão em fração, o incluir vai junto, e o filtro guardado volta aos campos (17, 18, 25)", async () => {
    const { user } = renderApp("mercado/rastreador");
    await table();
    await user.type(screen.getByRole("textbox", { name: "Diferença para o Ibovespa mínimo (p.p.)" }), "0");
    await user.type(screen.getByRole("textbox", { name: "Valorização no período mínimo (%)" }), "10");
    await waitFor(() => expect(lastCriteria()?.ranges).toMatchObject({ excess_return: { min: 0 }, price_return: { min: 0.1 } }));
    const group = screen.getByRole("group", { name: /^Valorização no período/ });
    await user.click(within(group).getByRole("checkbox", { name: "Incluir quem não tem o dado" }));
    await waitFor(() => expect(lastCriteria()?.include_missing).toContain("price_return"));
    await user.type(screen.getByRole("textbox", { name: /Guardar os critérios de agora/ }), "Acima");
    await user.click(screen.getByRole("button", { name: "Guardar" }));
    const picker = await screen.findByRole("combobox", { name: "Filtros guardados" });
    await waitFor(() => expect(within(picker).getByRole("option", { name: "Acima (ações, 12 meses)" })).toBeInTheDocument());
    const saved = savedScreens()[0]?.criteria;
    expect(saved).toMatchObject({ period: "12m" });
    expect(saved).not.toHaveProperty("benchmark");
    expect(saved).not.toHaveProperty("beat");
    await user.click(screen.getByRole("button", { name: "Limpar os critérios" }));
    expect(screen.getByRole("textbox", { name: "Valorização no período mínimo (%)" })).toHaveValue("");
    await user.selectOptions(picker, "Acima (ações, 12 meses)");
    expect(screen.getByRole("textbox", { name: "Diferença para o Ibovespa mínimo (p.p.)" })).toHaveValue("0");
    expect(screen.getByRole("textbox", { name: "Valorização no período mínimo (%)" })).toHaveValue("10");
  });

  it("guarda a referência sozinha em benchmark e várias em beat, na ordem das fichas (25)", async () => {
    window.localStorage.setItem(STOCKS_STORAGE_ID, '["CDI"]');
    const { user } = renderApp("mercado/rastreador");
    await settled({ benchmark: "CDI" });
    await user.type(screen.getByRole("textbox", { name: /Guardar os critérios de agora/ }), "Só CDI");
    await user.click(screen.getByRole("button", { name: "Guardar" }));
    await waitFor(() => expect(savedScreens()).toHaveLength(1));
    expect(savedScreens()[0]?.criteria).toMatchObject({ benchmark: "CDI" });
    await user.click(chip("Ibovespa · padrão"));
    await addTicker(user, "FORT", /FORT3/);
    await settled({ beat: ["IBOV", "CDI", "FORT3"] });
    await user.type(screen.getByRole("textbox", { name: /Guardar os critérios de agora/ }), "Três");
    await user.click(screen.getByRole("button", { name: "Guardar" }));
    await waitFor(() => expect(savedScreens()).toHaveLength(2));
    expect(savedScreens()[1]?.criteria).toMatchObject({ beat: ["IBOV", "CDI", "FORT3"] });
  });

  it("ordena pela Contra no servidor e mantém a ordem quando a referência muda (19, 20)", async () => {
    const { user } = renderApp("mercado/rastreador");
    await table();
    const pick = screen.getByRole("combobox", { name: "Ordenar por" });
    const names = within(pick)
      .getAllByRole("option")
      .map((option) => option.textContent);
    expect(names).toEqual(expect.arrayContaining(["Valorização no período", "Retorno total no período", "Diferença para o Ibovespa (p.p.)"]));
    await user.selectOptions(pick, "Diferença para o Ibovespa (p.p.)");
    await settled({ sort: "excess_return" });
    const direction = lastCriteria()?.direction;
    await waitFor(() => expect(window.localStorage.getItem(SORT_STORAGE_ID)).toContain('"by":"excess_return"'));
    await user.click(chip("CDI"));
    await settled({ beat: ["IBOV", "CDI"], sort: "excess_return", direction });
    expect(within(screen.getByRole("combobox", { name: "Ordenar por" })).getByRole("option", { name: "Diferença para a maior referência, o Ibovespa (p.p.)" })).toBeInTheDocument();
  });

  it("o cabeçalho tem o termo e a seta separados (32)", async () => {
    const { user } = renderApp("mercado/rastreador");
    await table();
    for (const name of ["Ordenar por Valorização no período", "Ordenar por Retorno total no período", "Ordenar por Diferença para o Ibovespa (p.p.)"]) {
      expect(screen.getByRole("button", { name })).toBeInTheDocument();
    }
    await user.click(within(await table()).getByRole("button", { name: "Valorização" }));
    expect(await screen.findByText(/Quanto o preço de um papel variou no período/)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Ordenar por Valorização no período" }));
    await settled({ sort: "price_return" });
  });
});

describe("Rastreador: datas, motivos e avisos", () => {
  it("a linha que foge da janela comum diz a data dela, sob a valorização (21)", async () => {
    window.localStorage.setItem(PERIOD_STORAGE_ID, "ytd");
    renderApp("mercado/rastreador");
    expect((await cell("ALFA4", /^Valorização/)).textContent).toBe("+8,41%, desde 23/12/2025");
    expect((await cell("DELT3", /^Valorização/)).textContent).toBe("+16,10%, até 20/11/2026");
    expect((await cell("HOLD4", /^Valorização/)).textContent).toBe("+19,02%, de 17/12/2025 a 25/11/2026");
    expect((await cell("FORT3", /^Valorização/)).textContent).toBe("+22,45%");
  });

  it("o preço de mais de 5 pregões atrás diz a data dele com o relógio, e o porquê no toque", async () => {
    setMarketUniverse(sampleUniverse().map((row) => (row.symbol === "RECU3" ? { ...row, price_date: "2026-11-18", stale_price: true } : row)));
    const { user } = renderApp("mercado/rastreador");
    const price = await cell("RECU3", /^Preço/);
    const mark = within(price).getByRole("button", { name: /^Preço de 18\/11\/2026: fechamento de mais de 5 pregões/ });
    expect(mark).toHaveTextContent("preço de 18/11");
    expect(mark.querySelector("svg")).not.toBeNull();
    await user.click(mark);
    expect(await within(price).findByText(/O último fechamento do lote padrão é de 18\/11\/2026/)).toBeInTheDocument();
    // A linha com o preço do pregão da tabela não tem marca nenhuma.
    expect(within(await cell("FORT3", /^Preço/)).queryByRole("button")).toBeNull();
    expect((await cell("FORT3", /^Preço/)).textContent).not.toMatch(/preço de/);
  });

  it("o sem número diz o motivo do retorno (22)", async () => {
    renderApp("mercado/rastreador");
    expect(within(await cell("NOVA3", /^Valorização/)).getAllByText(/começou a ser negociado depois dela/).length).toBeGreaterThan(0);
    expect(within(await cell("RECU3", /^Retorno total/)).getAllByText(/evento no período que o Prumo não ajusta/).length).toBeGreaterThan(0);
    expect(within(await cell("GAMA11", /^Retorno total/)).getAllByText(/proventos do período ainda sem leitura completa na B3/).length).toBeGreaterThan(0);
    expect((await cell("GAMA11", /^Valorização/)).textContent).toBe("+7,33%");
  });

  it("o histórico em leitura avisa com a contagem; com faixa de retorno, fala do incluir (23)", async () => {
    setHistoryPending(true);
    const { user } = renderApp("mercado/rastreador");
    expect(await screen.findByText(/^Histórico em leitura/)).toHaveTextContent(
      "Histórico em leitura: 7 de 8 ações ainda estão sem retorno porque o Prumo está lendo os pregões dos últimos 13 meses. Na primeira leitura, isso leva algumas horas; os números aparecem sozinhos.",
    );
    await user.type(screen.getByRole("textbox", { name: "Retorno total no período mínimo (%)" }), "1");
    expect(await screen.findByText(/a menos que você marque “incluir quem não tem o dado”/)).toBeInTheDocument();
  });

  it("num banco sem a tabela montada, abre sem datas e sem quebrar, com o período sem janela", async () => {
    // `null` é o contrato; o código com as datas nulas é o que um servidor de antes mandava.
    for (const period of [null, { code: "12m", base_date: null, base_session: null, end_date: null }]) {
      server.use(
        http.post("/api/v1/market/screen", () =>
          HttpResponse.json({
            as_of: null,
            computed_at: null,
            total: 0,
            page: 1,
            page_size: 500,
            rows: [],
            facets: { sectors: [], segments: [], universe: 0, returns_pending: 0 },
            period,
            benchmarks: [
              { code: "IBOV", label: "Ibovespa", kind: "index", total_return: null, base_date: null, end_date: null, value_as_of: null, gap: "history_pending" },
            ],
          }),
        ),
      );
      const { unmount } = renderApp("mercado/rastreador");
      expect(await screen.findByText(/ainda está sendo montada/)).toBeInTheDocument();
      await waitFor(() => expect(chip("Ibovespa · padrão")).toHaveAttribute("aria-pressed", "true"));
      expect(document.querySelector(".market-returns__window")).toBeNull();
      expect(subtitle()).not.toMatch(/Retorno em 12 meses, de/);
      unmount();
    }
  });

  it("sem pendência, nenhum aviso de histórico (23)", async () => {
    renderApp("mercado/rastreador");
    await table();
    expect(screen.queryByText(/^Histórico em leitura/)).not.toBeInTheDocument();
  });

  it("Limpar os critérios esvazia as faixas do retorno e mantém período e referências (24, 29)", async () => {
    window.localStorage.setItem(PERIOD_STORAGE_ID, "ytd");
    window.localStorage.setItem(STOCKS_STORAGE_ID, '["IBOV","CDI"]');
    const { user } = renderApp("mercado/rastreador");
    await settled({ period: "ytd", beat: ["IBOV", "CDI"] });
    // Só período e referências não contam como critério.
    expect(screen.getByRole("heading", { name: "8 ações negociadas nos últimos pregões" })).toBeInTheDocument();
    await user.type(screen.getByRole("textbox", { name: "Valorização no período mínimo (%)" }), "5");
    const group = screen.getByRole("group", { name: /^Valorização no período/ });
    await user.click(within(group).getByRole("checkbox", { name: "Incluir quem não tem o dado" }));
    await user.click(screen.getByRole("button", { name: "Limpar os critérios" }));
    expect(screen.getByRole("textbox", { name: "Valorização no período mínimo (%)" })).toHaveValue("");
    expect(within(group).getByRole("checkbox", { name: "Incluir quem não tem o dado" })).not.toBeChecked();
    expect(screen.getByRole("button", { name: "No ano" })).toHaveAttribute("aria-pressed", "true");
    expect(chip("CDI")).toHaveAttribute("aria-pressed", "true");
    expect(await screen.findByRole("heading", { name: "8 ações negociadas nos últimos pregões" })).toBeInTheDocument();
  });
});

describe("Rastreador: filtros guardados e a troca de tabela", () => {
  it("o filtro novo traz período e referências, que ficam lembrados; o antigo volta ao padrão (26, 27)", async () => {
    savedScreens([
      { id: "s-1", name: "Bancos", criteria: { universe: "stocks", period: "ytd", beat: ["IBOV", "CDI"] }, created_at: "2026-11-30T12:00:00Z" },
      { id: "s-2", name: "Antigo", criteria: { universe: "stocks" }, created_at: "2026-11-30T12:00:00Z" },
    ]);
    const { user } = renderApp("mercado/rastreador");
    const picker = await screen.findByRole("combobox", { name: "Filtros guardados" });
    expect(await within(picker).findByRole("option", { name: "Bancos (ações, no ano)" })).toBeInTheDocument();
    expect(within(picker).getByRole("option", { name: "Antigo (ações)" })).toBeInTheDocument();
    await user.selectOptions(picker, "Bancos (ações, no ano)");
    await settled({ period: "ytd", beat: ["IBOV", "CDI"] });
    await waitFor(() => expect(window.localStorage.getItem(STOCKS_STORAGE_ID)).toBe('["IBOV","CDI"]'));
    expect(window.localStorage.getItem(PERIOD_STORAGE_ID)).toBe("ytd");
    await user.selectOptions(picker, "Antigo (ações)");
    // A tabela de 12 meses com a padrão já estava na memória: volta sem pedido novo.
    await waitFor(() => expect(screen.getByRole("button", { name: "12 meses" })).toHaveAttribute("aria-pressed", "true"));
    await waitFor(() => expect(window.localStorage.getItem(STOCKS_STORAGE_ID)).toBeNull());
    expect(window.localStorage.getItem(PERIOD_STORAGE_ID)).toBe("12m");
    expect(chip("Ibovespa · padrão")).toHaveAttribute("aria-pressed", "true");
  });

  it("FIIs mantém o período e usa as referências lembradas deles (28)", async () => {
    window.localStorage.setItem(FUNDS_STORAGE_ID, '["IFIX","CDI"]');
    const { user } = renderApp("mercado/rastreador");
    await table();
    await user.click(screen.getByRole("button", { name: "No ano" }));
    await settled({ period: "ytd" });
    await user.click(screen.getByRole("button", { name: "FIIs" }));
    await settled({ universe: "funds", period: "ytd", beat: ["IFIX", "CDI"] });
    expect(chip("IFIX · padrão")).toHaveAttribute("aria-pressed", "true");
    expect(chip("CDI")).toHaveAttribute("aria-pressed", "true");
  });

  it("o subtítulo é igual com o olho fechado: não há R$ nele (30)", async () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    renderApp("mercado/rastreador");
    await table();
    expect(subtitle()).toContain("Retorno em 12 meses, de 27/11/2025 a 27/11/2026; Ibovespa no período: +22,10%.");
  });
});

describe("Rastreador: teclado", () => {
  it("Enter e Espaço alternam a ficha, e o foco fica nela (35)", async () => {
    const { user } = renderApp("mercado/rastreador");
    await table();
    const cdi = chip("CDI");
    cdi.focus();
    await user.keyboard("{Enter}");
    expect(cdi).toHaveAttribute("aria-pressed", "true");
    expect(cdi).toHaveFocus();
    await user.keyboard(" ");
    expect(cdi).toHaveAttribute("aria-pressed", "false");
    expect(cdi).toHaveFocus();
  });
});
