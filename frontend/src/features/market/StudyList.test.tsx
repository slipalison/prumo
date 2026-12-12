import { screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { describe, expect, it } from "vitest";
import type { StudyList } from "../../api/studyListTypes";
import { renderApp } from "../../test/render";
import { server } from "../../test/server";
import { disableStudySec, failStudyList, fillStudyList, setStudyItems, studyItem } from "../../test/studyListHandlers";
import { usAsset } from "../../test/usFundamentalsHandlers";
import { createMoney } from "../../lib/money";
import {
  answersDetail,
  countText,
  incomeMarks,
  outOfScale,
  STUDY_NOTICE,
  studySummary,
  studyTitle,
  yield12mLine,
  yieldLine,
} from "./studyListStory";

/** A tabela da lista de estudo. */
async function studyTable() {
  return screen.findByRole("table", { name: /^Lista de estudo dos EUA/ });
}

function list(overrides: Partial<StudyList> = {}): StudyList {
  return { limit: 100, count: 0, sec_disabled: false, items: [], ...overrides };
}

describe("as frases da lista de estudo", () => {
  it("contam o limite, dizem a base do rendimento e o motivo de quem está fora", () => {
    expect(countText({ count: 3, limit: 100 })).toBe("3 de 100 papéis");
    expect(countText({ count: 100, limit: 100 })).toBe("100 de 100: a lista está cheia");
    expect(studyTitle(0)).toBe("Lista de estudo dos EUA");
    expect(studyTitle(1)).toBe("1 papel dos EUA na lista de estudo");
    const income = studyItem().income;
    if (!income) throw new Error("sem renda");
    expect(yieldLine(income)).toBe("0,47% pela média de 5 anos");
    expect(yield12mLine(income)).toBe("0,52% nos 12 meses");
    expect(yieldLine({ ...income, years: 1 })).toBe("0,47% pelos 12 meses");
    expect(yieldLine({ ...income, yield_percent: null })).toBe("sem preço em reais para o rendimento");
    expect(yield12mLine({ ...income, yield_12m_percent: null })).toBeNull();
    // O Yahoo não tem o papel: a linha diz isso, e a marca não se repete.
    const none = { code: "no_source_history", percent: null, years: null, window: null, amount: null, yahoo: null, b3: null };
    const missing = { ...income, yield_percent: null, yield_12m_percent: null, years: 0, marks: [none] };
    expect(yieldLine(missing)).toBe("sem histórico de proventos na fonte");
    expect(incomeMarks(missing, createMoney(false))).toEqual([]);
    expect(answersDetail({ answers: null, status: "sec_disabled" })).toBe("fora da régua");
    expect(answersDetail({ answers: null, status: "pending" })).toMatch(/ainda sem resposta/);
    expect(answersDetail(studyItem({ answers: { checklists: ["stocks"], rules: 1, yes: 1, no: 0, no_data: 0, computed_at: "" } }))).toBe(
      "de 1 critério calculável seu",
    );
    expect(outOfScale("no_sec_data")).toBe(true);
    expect(outOfScale("ready")).toBe(false);
  });

  it("o título-conclusão diz a contagem, quem está fora e quem ainda está em leitura", () => {
    expect(studySummary(list())).toBe("Nenhum papel dos EUA na lista de estudo.");
    const items = [studyItem(), studyItem({ symbol: "B", status: "pending" }), studyItem({ symbol: "C", status: "no_sec_data" })];
    expect(studySummary(list({ count: 3, items }))).toBe("1 fica fora da régua, com o motivo. 1 ainda em leitura.");
    expect(studySummary(list({ count: 1, sec_disabled: true, items: [studyItem({ status: "sec_disabled" })] }))).toBe(
      "A leitura da SEC está desligada: os papéis ficam fora da régua até ela voltar.",
    );
    expect(studySummary(list({ count: 1, items: [studyItem()] }))).toMatch(/^Todos lidos/);
    expect(studySummary(list({ count: 100, items: [studyItem()] }))).toBe("A lista está cheia.");
  });
});

describe("Seguidos › lista de estudo dos EUA", () => {
  it("mostra cada papel com a leitura, a régua, o rendimento nas duas bases e o aviso fixo", async () => {
    renderApp("mercado/seguidos");
    const table = await studyTable();
    expect(screen.getByRole("heading", { name: "4 papéis dos EUA na lista de estudo" })).toBeInTheDocument();
    expect(screen.getByText(STUDY_NOTICE)).toBeInTheDocument();
    expect(screen.getByText("1 fica fora da régua, com o motivo. 1 ainda em leitura.")).toBeInTheDocument();
    expect(screen.getByText("4 de 100 papéis")).toBeInTheDocument();
    const xmpl = within(table).getByRole("row", { name: /XMPL/ });
    expect(within(xmpl).getByText("Exemplo Corp · Ação dos EUA · Ações Internacionais")).toBeInTheDocument();
    expect(within(xmpl).getByText("lido")).toBeInTheDocument();
    expect(within(xmpl).getByText("6 sim · 1 não · 2 sem dado")).toBeInTheDocument();
    expect(within(xmpl).getByText("de 9 critérios calculáveis seus")).toBeInTheDocument();
    expect(within(xmpl).getByText("0,47% pela média de 5 anos")).toBeInTheDocument();
    expect(within(xmpl).getByText("0,52% nos 12 meses")).toBeInTheDocument();
    expect(within(xmpl).getByRole("link", { name: "XMPL" })).toHaveAttribute("href", "#/mercado/ativo/XMPL");
    // O andamento do questionário, que leva à seção onde se responde.
    expect(within(xmpl).getByRole("link", { name: "2 de 8 perguntas respondidas de XMPL" })).toHaveAttribute("href", "#/mercado/ativo/XMPL?secao=seus-criterios");
    // A nota do questionário, com o nome e o número da página do ativo.
    expect(xmpl.querySelector('td[data-label="Nota"]')).toHaveTextContent("nota até agora +2");
    expect(within(table).getByRole("button", { name: "Sobre a nota do questionário" })).toBeInTheDocument();
    // O papel ainda sem dado: em leitura, sem régua e sem renda, com a frase.
    const reit = within(table).getByRole("row", { name: /XREIT/ });
    expect(within(reit).getByText(/lendo: a SEC e o Yahoo leem na próxima volta/)).toBeInTheDocument();
    expect(within(reit).getByText(/ainda sem resposta/)).toBeInTheDocument();
    expect(within(reit).getByText("ainda sem dado de proventos")).toBeInTheDocument();
    // As marcas com o nome escrito: o corte sai sem o sinal ("31% abaixo").
    const etf = within(table).getByRole("row", { name: /XETF/ });
    expect(within(etf).getByText("Média de 3 anos")).toBeInTheDocument();
    expect(within(etf).getByText("Cortou: 12 meses 31% abaixo da média dos anos anteriores")).toBeInTheDocument();
    expect(within(etf).getByText(/ETF dos EUA/)).toBeInTheDocument();
    // Fora da régua, com o motivo.
    const off = within(table).getByRole("row", { name: /XOFF/ });
    expect(within(off).getByText("fora da régua: a SEC não tem balanço deste papel")).toBeInTheDocument();
    expect(within(off).getByText("fora da régua")).toBeInTheDocument();
    expect(document.body.textContent).not.toMatch(/melhor|barat|oportunidade|compre/i);
  });

  it("vazia: diz como pôr, e o aviso continua", async () => {
    setStudyItems([]);
    renderApp("mercado/seguidos");
    expect(await screen.findByText(/Nenhum papel dos EUA na lista\. Ponha pela busca acima/)).toBeInTheDocument();
    expect(screen.getByText("Nenhum papel dos EUA na lista de estudo.")).toBeInTheDocument();
    expect(screen.getByText(STUDY_NOTICE)).toBeInTheDocument();
    expect(screen.getByText("0 de 100 papéis")).toBeInTheDocument();
  });

  it("cheia: a contagem diz, o botão para, e o servidor recusa com a frase da lista", async () => {
    fillStudyList();
    const { user } = renderApp("mercado/seguidos");
    await studyTable();
    expect(screen.getByText(/100 de 100: a lista está cheia\. Tire um papel para pôr outro\./)).toBeInTheDocument();
    await user.type(screen.getByRole("combobox", { name: "Papel dos EUA (ação, REIT ou ETF)" }), "XNEW");
    expect(screen.getByRole("button", { name: "Pôr na lista" })).toBeDisabled();
    // Tirando um, o botão volta; o servidor que encheu nesse meio-tempo recusa com o código.
    await user.click(within(await studyTable()).getByRole("button", { name: "Tirar da lista FIC00" }));
    await waitFor(() => expect(screen.getByRole("button", { name: "Pôr na lista" })).toBeEnabled());
    server.use(
      http.post("/api/v1/study-list", () =>
        HttpResponse.json({ code: "study_list_full", title: "cheia", status: 422 }, { status: 422, headers: { "Content-Type": "application/problem+json" } }),
      ),
    );
    await user.click(screen.getByRole("button", { name: "Pôr na lista" }));
    expect(await screen.findByText("A lista de estudo está cheia (100 papéis). Tire um papel da lista para pôr outro.")).toBeInTheDocument();
  });

  it("sem a SEC: o aviso diz, cada papel fica fora da régua com o motivo, e o resto continua", async () => {
    disableStudySec();
    renderApp("mercado/seguidos");
    const table = await studyTable();
    expect(screen.getByText(/A leitura da SEC está desligada neste servidor/)).toBeInTheDocument();
    const xmpl = within(table).getByRole("row", { name: /XMPL/ });
    expect(within(xmpl).getByText("fora da régua: a leitura da SEC está desligada no servidor")).toBeInTheDocument();
    expect(within(xmpl).getByText("fora da régua")).toBeInTheDocument();
    expect(within(xmpl).getByText("0,47% pela média de 5 anos")).toBeInTheDocument();
  });

  it("põe um papel com a classe escolhida e tira outro", async () => {
    const { user } = renderApp("mercado/seguidos");
    await studyTable();
    await user.type(screen.getByRole("combobox", { name: "Papel dos EUA (ação, REIT ou ETF)" }), "abcd");
    await user.selectOptions(screen.getByRole("combobox", { name: "Classe" }), "us_reits");
    await user.click(screen.getByRole("button", { name: "Pôr na lista" }));
    expect(await screen.findByText(/ABCD entrou na lista de estudo como REITs/)).toBeInTheDocument();
    const row = await within(await studyTable()).findByRole("row", { name: /ABCD/ });
    expect(within(row).getByText(/REIT · REITs/)).toBeInTheDocument();
    expect(within(row).getByText(/lendo/)).toBeInTheDocument();
    expect(within(row).getByText("sem cotação ainda")).toBeInTheDocument();

    // Quem já está fica, com a classe trocada.
    await user.type(screen.getByRole("combobox", { name: "Papel dos EUA (ação, REIT ou ETF)" }), "xmpl");
    await user.click(screen.getByRole("button", { name: "Pôr na lista" }));
    expect(await screen.findByText("XMPL já estava na lista de estudo; a classe ficou REITs.")).toBeInTheDocument();

    await user.click(within(await studyTable()).getByRole("button", { name: "Tirar da lista XREIT" }));
    await waitFor(() => expect(within(screen.getByRole("table", { name: /^Lista de estudo dos EUA/ })).queryByRole("row", { name: /XREIT/ })).toBeNull());
  });

  it("o símbolo da B3 na busca não entra: a frase manda para Seguir", async () => {
    const { user } = renderApp("mercado/seguidos");
    await studyTable();
    await user.type(screen.getByRole("combobox", { name: "Papel dos EUA (ação, REIT ou ETF)" }), "knri");
    await user.click(await screen.findByRole("option", { name: /KNRI/ }));
    expect(screen.getByText("A lista de estudo é para papéis dos EUA. Para a B3, use Seguir, acima.")).toBeInTheDocument();
  });

  it("a lista que não abre diz o erro", async () => {
    failStudyList(true);
    renderApp("mercado/seguidos");
    expect(await screen.findByText(/Algo deu errado do nosso lado/)).toBeInTheDocument();
  });
});

describe("Seguidos › lista de estudo dos EUA › ordenar", () => {
  const papers = (table: HTMLElement) => within(table).getAllByRole("link", { name: /^X[A-Z]+$/ }).map((link) => link.textContent);

  it("abre pelo papel; Leitura põe quem está em leitura antes, Preço compara em reais, e o 12 meses fica no Ordenar por", async () => {
    const { user } = renderApp("mercado/seguidos");
    const table = await studyTable();
    const panel = screen.getByRole("region", { name: "4 papéis dos EUA na lista de estudo" });
    expect(papers(table)).toEqual(["XETF", "XMPL", "XOFF", "XREIT"]);
    expect(within(table).getByRole("columnheader", { name: /^Papel/ })).toHaveAttribute("aria-sort", "ascending");
    await user.click(within(table).getByRole("button", { name: "Leitura" }));
    expect(papers(table)).toEqual(["XREIT", "XOFF", "XETF", "XMPL"]);
    await user.click(within(table).getByRole("button", { name: "Preço" }));
    expect(papers(table)).toEqual(["XETF", "XMPL", "XREIT", "XOFF"]);
    const pick = within(panel).getByRole("combobox", { name: "Ordenar por" });
    expect(within(pick).getByRole("option", { name: "Rendimento, 12 meses" })).toBeInTheDocument();
    expect(within(table).queryByRole("button", { name: "Rendimento, 12 meses" })).not.toBeInTheDocument();
    // "Ação" (Tirar da lista) não ordena.
    expect(within(table).queryByRole("button", { name: "Ação" })).not.toBeInTheDocument();
    expect(localStorage.getItem("prumo.sort.v1.mercado.estudo")).toBe('{"by":"price","dir":"desc"}');
    // A de Seguidos é outra ordem.
    expect(localStorage.getItem("prumo.sort.v1.mercado.seguidos")).toBeNull();
  });

  it("sem régua (em leitura) vai para o fim por Seus critérios, nos dois sentidos", async () => {
    const { user } = renderApp("mercado/seguidos");
    const table = await studyTable();
    await user.click(within(table).getByRole("button", { name: "Seus critérios" }));
    expect(papers(table).at(-1)).toBe("XREIT");
    await user.click(within(table).getByRole("button", { name: "Seus critérios" }));
    expect(papers(table).at(-1)).toBe("XREIT");
  });
});

describe("Página do ativo dos EUA › Pôr na lista de estudo", () => {
  it("põe e tira o papel, com a contagem e o aviso", async () => {
    setStudyItems([]);
    const { user } = renderApp("mercado/ativo/XREIT");
    const panel = await screen.findByRole("region", { name: "Lista de estudo" });
    expect(within(panel).getByText(/A lista tem 0 de 100 papéis/)).toBeInTheDocument();
    expect(within(panel).getByText(STUDY_NOTICE)).toBeInTheDocument();
    expect(within(panel).getByText("como REITs")).toBeInTheDocument();
    await user.click(within(panel).getByRole("button", { name: "Pôr na lista de estudo" }));
    expect(await within(panel).findByText(/XREIT está na sua lista de estudo \(1 de 100\)/)).toBeInTheDocument();
    expect(within(panel).getByRole("link", { name: "Ver em Seguidos" })).toHaveAttribute("href", "#/mercado/seguidos");
    await user.click(within(panel).getByRole("button", { name: "Tirar da lista de estudo" }));
    expect(await within(panel).findByRole("button", { name: "Pôr na lista de estudo" })).toBeInTheDocument();
  });

  it("cheia: o botão para e a frase diz onde tirar", async () => {
    fillStudyList();
    renderApp("mercado/ativo/XMPL");
    const panel = await screen.findByRole("region", { name: "Lista de estudo" });
    expect(within(panel).getByText(/A lista de estudo está cheia \(100 de 100\)/)).toBeInTheDocument();
    expect(within(panel).getByRole("button", { name: "Pôr na lista de estudo" })).toBeDisabled();
  });

  it("o papel da carteira não ganha o botão: a régua dele já está na aba Nota", async () => {
    server.use(http.get("/api/v1/market/us/:symbol", () => HttpResponse.json(usAsset("XMPL", { asset_id: "a-1" }))));
    renderApp("mercado/ativo/XMPL");
    expect(await screen.findByRole("link", { name: "Na sua carteira" })).toBeInTheDocument();
    expect(screen.queryByRole("region", { name: "Lista de estudo" })).toBeNull();
  });
});
