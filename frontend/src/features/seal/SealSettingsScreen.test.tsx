import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { followSymbols, marketSuggestions, unfollowSymbols } from "../../test/marketHandlers";
import { renderApp } from "../../test/render";
import { fakeSeal, gradeEveryFundSegment, patchSeal, setSealGrade, setSealScenario } from "../../test/sealFake";
import { failSeal, sealRequests } from "../../test/sealHandlers";
import { ADVICE } from "../../test/riskPages";
import { getDb, server } from "../../test/server";
import { GRADE_ANSWERS_TITLE, GRADE_KEY, GRADE_OPINION, GRADE_QUESTIONS, GRADE_QUESTIONS_TITLE } from "./sealText";

/*
 * Ajustes › Selo Prumo. A carteira do banco falso tem ITSA4 e cinco FIIs; os
 * seguidos entram pelo teste. Números e papéis inventados.
 */

const VIEW_ID = "prumo.view.selo.segmentos";
const STORAGE_ID = "prumo.sort.v1.selo.segmentos";
const BANKS = "Financeiro|Intermediários Financeiros|Bancos";

const picker = (name: string) => screen.getByRole("group", { name: `Nota de estabilidade: ${name}` });
const pill = (row: string, grade: string) => within(picker(row)).getByRole("button", { name: grade });
const lineOf = (row: string) => picker(row).parentElement?.querySelector(".seal-line") as HTMLElement;
/** A região viva do selo é a última da página; as tabelas têm a da ordem. */
const live = () => document.querySelector(".seal-settings > [aria-live='polite']");
const task = () => document.getElementById("notas-de-estabilidade") as HTMLElement;
const title = () => task().querySelector("h2")?.textContent;
const own = () => document.getElementById("os-seus-ativos") as HTMLElement;
const funds = () => screen.getByRole("region", { name: "FIIs, por segmento" });
const stocks = () => screen.getByRole("region", { name: "Ações, por setor e segmento" });
const rowNames = (panel: HTMLElement) => [...panel.querySelectorAll(".grade-rows > .grade-row > .grade-row__main > .grade-row__name")].map((n) => n.textContent);
const sectorRow = (name: string) => picker(name).closest(".grade-row") as HTMLElement;
/** O que o leitor de tela lê numa célula: sem o desenho em duas linhas, que repete a frase. */
function heard(cell: Element) {
  const copy = cell.cloneNode(true) as Element;
  for (const hidden of copy.querySelectorAll("[aria-hidden='true']")) hidden.remove();
  return copy.textContent;
}
/** A linha de um ativo na tabela dele, com as células em texto. */
const assetRow = (symbol: string) => within(own()).getByRole("link", { name: symbol }).closest("tr") as HTMLElement;
const assetCells = (symbol: string) => [...assetRow(symbol).querySelectorAll("td")].slice(0, 3).map(heard);
const symbols = () => [...own().querySelectorAll(".own-grades__symbol")].map((n) => n.textContent);
const openAsset = (symbol: string) => within(own()).getByRole("button", { name: new RegExp(` a nota de ${symbol}$`) });
const field = (name: RegExp | string) => screen.getByRole<HTMLInputElement>("textbox", { name });
const DEBT_MET = "Dívida líquida/EBITDA, atende até, em vezes";
const DEBT_CAUTION = "Dívida líquida/EBITDA, atenção até, em vezes";

async function open(path = "ajustes/selo") {
  const rendered = renderApp(path);
  await waitFor(() => expect(document.getElementById("notas-de-estabilidade")).not.toBeNull());
  return rendered;
}

function leave(input: HTMLElement) {
  fireEvent.blur(input);
}

function type(input: HTMLInputElement, text: string) {
  fireEvent.change(input, { target: { value: text } });
}

beforeEach(() => {
  followSymbols(["FORT3", "ALFA4", "GAMA11", "TIJO11"]);
  getDb().assets = getDb().assets.filter((a) => a.symbol !== "TAEE11");
});

afterEach(() => vi.restoreAllMocks());

describe("Ajustes › Selo Prumo: o tamanho do que falta", () => {
  it("só os FIIs são tarefa: N segmentos, N toques, e o título e a barra respondem a cada um", async () => {
    const { user } = await open();
    expect(title()).toMatch(/^Faltam 4 notas de estabilidade, para \d+ dos seus \d+ ativos$/);
    expect(task()).toHaveTextContent("As das ações já vêm calculadas; as dos FIIs são suas.");
    expect(within(task()).getByText(/^Dos seus \d+ ativos, 4 têm a nota calculada e \d estão sem nota\.$/)).toBeInTheDocument();
    expect(task()).toHaveTextContent("Na B3 inteira: 337 de 339 ações têm a calculada e nenhuma tem a sua. Dos 209 FIIs, nenhum tem a sua.");
    // O número de ativos do título é o da barra embaixo dele.
    const without = /para (\d+) dos seus/.exec(title() ?? "")?.[1];
    expect(task().querySelector(".task-bar__labels")).toHaveTextContent(`${without} sem nota`);
    for (const [i, name] of ["Lajes Corporativas", "Logística", "Multicategoria", "Sem segmento declarado"].entries()) {
      expect(lineOf(name)).toHaveTextContent(/^Falta a sua nota$/);
      await user.click(pill(name, "Estável"));
      const left = 3 - i;
      const next = { 0: /^Os seus \d+ ativos têm nota de estabilidade$/, 1: /^Falta 1 nota de estabilidade, para 1 dos seus/ }[left] ?? new RegExp(`^Faltam ${left} notas de estabilidade`);
      await waitFor(() => expect(title()).toMatch(next));
    }
    await waitFor(() => expect(sealRequests.patches).toHaveLength(4));
    expect(task()).toHaveTextContent(/4 calculadas pelo Prumo e \d suas\./);
    // Nada falta: o botão principal some, e não há salvar nem diálogo.
    expect(within(task()).queryByRole("button")).toBeNull();
    expect(screen.queryByRole("button", { name: /salvar/i })).toBeNull();
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("o botão do alto leva à primeira que falta: o segmento de FII ou, sem ele, a ação que a B3 não classifica, já aberta", async () => {
    followSymbols(["SOLO3"]);
    const first = await open();
    await first.user.click(within(task()).getByRole("button", { name: /^Dar as \d que faltam$/ }));
    expect(picker("Lajes Corporativas").querySelector("button")).toHaveFocus();
    first.unmount();
    gradeEveryFundSegment();
    const second = await open();
    expect(title()).toMatch(/^Falta 1 nota de estabilidade/);
    await second.user.click(within(task()).getByRole("button", { name: "Dar a que falta" }));
    expect(openAsset("SOLO3")).toHaveAttribute("aria-expanded", "true");
    expect(pill("SOLO3", "Estável")).toHaveFocus();
  });

  it("os balanços ainda não chegaram: nada das ações é pedido, e as notas da pessoa já podem ser dadas", async () => {
    setSealScenario("stability-not-read");
    gradeEveryFundSegment();
    const { user } = await open();
    expect(title()).toBe("A nota de estabilidade das ações ainda está em cálculo");
    expect(within(task()).queryByRole("button")).toBeNull();
    expect(assetCells("FORT3")[0]).toBe("Ainda não lida");
    expect(openAsset("FORT3")).toHaveTextContent("Ver e trocar");
    expect(stocks()).not.toHaveTextContent("Falta a sua nota");
    await user.click(within(stocks()).getByRole("button", { name: "Comparar segmentos" }));
    expect(stocks()).toHaveTextContent("A comparação aparece quando o Prumo terminar de ler os balanços de todos os anos desde 2010.");
  });

  it("sem ativo da B3: o topo diz que as das ações já vêm calculadas, e as listas são um grupo só", async () => {
    unfollowSymbols(["FORT3", "ALFA4", "GAMA11", "TIJO11"]);
    getDb().assets = getDb().assets.filter((a) => a.asset_class !== "br_stocks" && a.asset_class !== "br_reits");
    await open();
    expect(title()).toBe("A nota de estabilidade das ações já vem calculada");
    expect(task().querySelector(".task-bar")).toBeNull();
    expect(own()).toHaveTextContent("Você ainda não tem ativos na carteira nem seguidos. Busque um acima para ver ou trocar a nota dele.");
    expect(screen.queryByRole("heading", { name: "Da sua carteira e dos seguidos" })).toBeNull();
    // Sem símbolo nenhum, nenhum pedido.
    expect(sealRequests.many).toEqual([]);
  });
});

describe("Ajustes › Selo Prumo: os seus ativos", () => {
  it("cada ativo com a nota que vale, a do segmento e o que o histórico fez; o título conta", async () => {
    setSealGrade("sector", "Financeiro", "unstable");
    setSealGrade("asset", "ALFA4", "unstable");
    await open();
    expect(own().querySelector("h2")).toHaveTextContent(/^Os seus \d+ ativos: 1 Estável, 1 Intermediário, 2 Instável e \d sem nota$/);
    expect(assetCells("FORT3")).toEqual(["Estável, calculadaUm degrau acima do segmento (Intermediário), pelo histórico", "Intermediário", "0 de 16 anos, sobe um degrau"]);
    expect(assetCells("ALFA4")).toEqual(["Instável, suaA calculada é Estável", "Estável", "2 de 16 anos, não muda"]);
    expect(assetCells("ITSA4")[0]).toMatch(/^Instável, sua, pelo setor/);
    expect(assetCells("TIJO11")).toEqual(["Falta a sua nota", "—", "—"]);
    expect(openAsset("TIJO11")).toHaveAccessibleName("Dar a nota de TIJO11");
    expect(within(own()).getByRole("link", { name: "FORT3" })).toHaveAttribute("href", "#/mercado/ativo/FORT3?secao=selo");
    // À vista, a quebra é escolhida: a nota em cima, a origem embaixo; o mesmo no histórico.
    const pairs = [...assetRow("FORT3").querySelectorAll(".cell-pair__words")].map((pair) => [pair.firstChild?.textContent, pair.lastChild?.textContent]);
    expect(pairs).toEqual([
      ["Estável", "calculada"],
      ["0 de 16 anos", "sobe um degrau"],
    ]);
  });

  it("a linha abre com a conta e as pílulas; trocar grava, avisa o que valia antes e volta à calculada", async () => {
    const { user } = await open();
    await user.click(openAsset("FORT3"));
    expect(openAsset("FORT3")).toHaveAttribute("aria-expanded", "true");
    const detail = document.getElementById(openAsset("FORT3").getAttribute("aria-controls") ?? "") as HTMLElement;
    expect(within(detail).getByRole("list", { name: "Por que Estável" })).toBeInTheDocument();
    expect(detail).toHaveTextContent("Vale só para FORT3, no lugar da calculada.");
    await user.click(pill("FORT3", "Instável"));
    await waitFor(() => expect(lineOf("FORT3")).toHaveTextContent("Gravado · antes: calculada ·Desfazer"));
    await waitFor(() => expect(assetCells("FORT3")[0]).toBe("Instável, suaA calculada é Estável"));
    await waitFor(() => expect(live()).toHaveTextContent("Gravado. FORT3: Instável, sua nota."));
    expect(within(detail).getByRole("list", { name: "Por que a calculada é Estável" })).toBeInTheDocument();
    await user.click(within(detail).getByRole("button", { name: "Voltar à calculada (Estável)" }));
    expect(sealRequests.patches.at(-1)).toEqual({ grades: [{ scope: "asset", key: "FORT3", grade: null }] });
    expect(pill("FORT3", "Estável")).toHaveFocus();
    await waitFor(() => expect(live()).toHaveTextContent("Gravado. FORT3: sem a sua nota."));
  });

  it("a busca põe outro ativo no topo, já aberto; ordenar o põe no lugar dele, e quem perde a nota não some", async () => {
    setSealGrade("asset", "BETA3", "perennial");
    const { user } = await open();
    // BETA3 não é da pessoa: está na tabela porque tem nota só dele, fora da contagem do título.
    expect(assetRow("BETA3")).toHaveTextContent("fora da sua carteira");
    const count = own().querySelector("h2")?.textContent;
    server.use(http.get("/api/v1/symbols", () => HttpResponse.json(marketSuggestions("NOVA"))));
    await user.type(within(own()).getByRole("combobox", { name: "Dar nota a outro ativo" }), "NOVA");
    await user.click(await within(await screen.findByRole("listbox", { name: "Sugestões" })).findByRole("option", { name: /NOVA3/ }));
    await waitFor(() => expect(symbols()[0]).toBe("NOVA3"));
    expect(openAsset("NOVA3")).toHaveAttribute("aria-expanded", "true");
    expect(own().querySelector("h2")?.textContent).toBe(count);
    await user.click(within(own()).getByRole("button", { name: "Ativo" }));
    await waitFor(() => expect(symbols()[0]).not.toBe("NOVA3"));
    expect(symbols()).toContain("NOVA3");

    await user.click(openAsset("BETA3"));
    await user.click(within(own()).getByRole("button", { name: "Voltar à calculada (Instável)" }));
    await waitFor(() => expect(assetCells("BETA3")[0]).toMatch(/^Instável, calculada/));
    await user.click(within(lineOf("BETA3")).getByRole("button", { name: "Desfazer" }));
    await waitFor(() => expect(assetCells("BETA3")[0]).toMatch(/^Estável, sua/));
  });

  it("a busca por quem não tem selo diz por quê, em vez de não fazer nada", async () => {
    const { user } = await open();
    server.use(http.get("/api/v1/symbols", () => HttpResponse.json(marketSuggestions("PAPL"))));
    await user.type(within(own()).getByRole("combobox", { name: "Dar nota a outro ativo" }), "PAPL");
    await user.click(await within(await screen.findByRole("listbox", { name: "Sugestões" })).findByRole("option", { name: /PAPL11/ }));
    expect(await within(own()).findByText("PAPL11 não tem selo: FII de papel.")).toBeInTheDocument();
  });
});

describe("Ajustes › Selo Prumo: as linhas de setor e de FII", () => {
  it("os da pessoa vêm primeiro, com os códigos na linha, e a ordem fica congelada", async () => {
    const { user } = await open();
    const start = rowNames(stocks());
    expect(start.slice(0, 3)).toEqual(["Bens Industriais", "Financeiro", "Utilidade Pública"]);
    expect(sectorRow("Utilidade Pública")).toHaveTextContent("60 ações · seus: ALFA4, GAMA11");
    await user.click(pill("Bens Industriais", "Instável"));
    await within(lineOf("Bens Industriais")).findByText(/Gravado/);
    expect(rowNames(stocks())).toEqual(start);
    // O FII que não declara o segmento é da pessoa (TRXF11): a linha dele fecha o primeiro grupo.
    const [mine] = [...funds().querySelectorAll(".grade-rows")];
    expect(mine?.lastElementChild?.querySelector(".grade-row__name")).toHaveTextContent("Sem segmento declarado");
  });

  it("a nota de setor cobre as calculadas, diz quem fica de fora, e o Desfazer devolve", async () => {
    setSealGrade("segment", BANKS, "unstable");
    const { user } = await open();
    expect(sectorRow("Financeiro")).toHaveTextContent("Calculadas: 1 Estável · 3 Intermediário · 1 Instável · 1 com a sua nota");
    await user.click(pill("Financeiro", "Estável"));
    await within(lineOf("Financeiro")).findByText(/Gravado · antes: calculadas/);
    expect(sectorRow("Financeiro")).toHaveTextContent("Sua nota. Vale para 5 segmentos, no lugar das calculadas. 1 segmento tem nota sua e fica com ela.");
    await waitFor(() => expect(live()).toHaveTextContent("Gravado. Financeiro: Estável, sua nota."));
    expect(sealRequests.patches).toEqual([{ grades: [{ scope: "sector", key: "Financeiro", grade: "perennial" }] }]);
    await user.click(within(lineOf("Financeiro")).getByRole("button", { name: "Desfazer" }));
    await within(lineOf("Financeiro")).findByText("Desfeito.");
    // O botão sumiu com o toque: o foco fica na linha, não no começo da página.
    expect(lineOf("Financeiro")).toHaveFocus();
    expect(sectorRow("Financeiro")).toHaveTextContent("Calculadas: 1 Estável");
    expect(sealRequests.patches.at(-1)).toEqual({ grades: [{ scope: "sector", key: "Financeiro", grade: null }] });
  });

  it("o segmento da pessoa está sempre à vista; os outros abrem num botão que diz quantos são", async () => {
    const { user } = await open();
    // ITSA4 é da carteira: o segmento dela aparece sem abrir nada.
    expect(sectorRow("Financeiro")).toContainElement(picker("Holdings Diversificadas"));
    expect(screen.queryByRole("group", { name: "Nota de estabilidade: Bancos" })).toBeNull();
    const toggle = within(sectorRow("Financeiro")).getByRole("button", { name: "Ver os outros 5 segmentos de Financeiro" });
    await user.click(toggle);
    expect(toggle).toHaveAttribute("aria-expanded", "true");
    expect(toggle).toHaveAccessibleName("Esconder os outros 5 de Financeiro");
    expect(document.getElementById(toggle.getAttribute("aria-controls") ?? "")).toContainElement(picker("Bancos"));
    expect(within(sectorRow("Saúde")).getByRole("button", { name: "Ver os 2 segmentos de Saúde" })).toBeInTheDocument();
  });

  it("o segmento diz a calculada, a do setor quando ela vence, e para onde a própria volta", async () => {
    setSealGrade("sector", "Financeiro", "perennial");
    const { user } = await open(`ajustes/selo?setor=${encodeURIComponent("Financeiro")}`);
    expect(lineOf("Bancos")).toHaveTextContent("Igual ao setor · calculada: Estável");
    expect(pill("Bancos", "Estável")).toHaveAttribute("aria-pressed", "false");
    expect(pill("Bancos", "Estável")).toHaveAccessibleDescription(/^Igual ao setor · calculada: Estável/);
    await user.click(pill("Bancos", "Instável"));
    await within(lineOf("Bancos")).findByText(/Gravado · antes: Estável, a do setor/);
    await user.click(pill("Bancos", "Intermediário"));
    // Por cima da própria, o Desfazer volta a ela: o caminho até a do setor continua na linha.
    await waitFor(() => expect(lineOf("Bancos")).toHaveTextContent("Gravado ·Desfazer·Voltar à do setor (Estável)"));
    await user.click(within(lineOf("Bancos")).getByRole("button", { name: "Voltar à do setor (Estável)" }));
    expect(sealRequests.patches.at(-1)?.grades).toEqual([{ scope: "segment", key: BANKS, grade: null }]);
    expect(pill("Bancos", "Estável")).toHaveFocus();
  });

  it("sem nota da pessoa, o segmento escreve a calculada e a parte dos anos no prejuízo", async () => {
    await open();
    const row = picker("Holdings Diversificadas").closest("li") as HTMLElement;
    expect(row).toHaveTextContent("20,9% dos anos com prejuízo da operação");
    expect(lineOf("Holdings Diversificadas")).toHaveTextContent(/^Calculada: Instável$/);
  });

  it("no FII, a nota dada tem o caminho de tirar", async () => {
    setSealGrade("fund_segment", "Logística", "perennial");
    const { user } = await open();
    expect(lineOf("Logística")).toHaveTextContent("Sua nota ·Tirar a nota");
    await user.click(within(lineOf("Logística")).getByRole("button", { name: "Tirar a nota" }));
    await within(lineOf("Logística")).findByText(/antes: Estável/);
    expect(sealRequests.patches.at(-1)).toEqual({ grades: [{ scope: "fund_segment", key: "Logística", grade: null }] });
    await waitFor(() => expect(live()).toHaveTextContent(/^Gravado\. Faltam 4 notas de estabilidade/));
  });

  it("toques rápidos em linhas diferentes gravam todos, sem um desfazer o outro", async () => {
    await open();
    act(() => {
      fireEvent.click(pill("Bens Industriais", "Estável"));
      fireEvent.click(pill("Financeiro", "Instável"));
      fireEvent.click(pill("Utilidade Pública", "Intermediário"));
      fireEvent.click(pill("Lajes Corporativas", "Estável"));
    });
    await waitFor(() => expect(sealRequests.patches).toHaveLength(4));
    for (const row of ["Bens Industriais", "Financeiro", "Utilidade Pública", "Lajes Corporativas"]) await within(lineOf(row)).findByText(/Gravado/);
    expect(pill("Bens Industriais", "Estável")).toHaveAttribute("aria-pressed", "true");
    expect(pill("Financeiro", "Instável")).toHaveAttribute("aria-pressed", "true");
    expect(pill("Utilidade Pública", "Intermediário")).toHaveAttribute("aria-pressed", "true");
    expect(pill("Lajes Corporativas", "Estável")).toHaveAttribute("aria-pressed", "true");
  });

  it("na falha o controle volta, a linha diz o que continua valendo e oferece tentar de novo", async () => {
    failSeal({ save: true });
    const { user } = await open();
    await user.click(pill("Financeiro", "Estável"));
    await within(lineOf("Financeiro")).findByText("Não deu para gravar. Continuam valendo as calculadas.");
    expect(pill("Financeiro", "Estável")).toHaveAttribute("aria-pressed", "false");
    await waitFor(() => expect(live()).toHaveTextContent("Não deu para gravar. Continuam valendo as calculadas."));
    failSeal({ save: false });
    await user.click(within(lineOf("Financeiro")).getByRole("button", { name: "Tentar de novo" }));
    await within(lineOf("Financeiro")).findByText(/Gravado/);
    expect(pill("Financeiro", "Estável")).toHaveAttribute("aria-pressed", "true");
  });

  it("a gravação que demora diz “Gravando…”", async () => {
    let release = () => undefined as void;
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    server.use(
      http.patch("/api/v1/seal/settings", async () => {
        await gate;
        return undefined;
      }),
    );
    await open();
    fireEvent.click(pill("Logística", "Estável"));
    // A linha para de dizer que falta no próprio toque; o "Gravando…" só vem se demorar.
    await waitFor(() => expect(lineOf("Logística")).not.toHaveTextContent("Falta a sua nota"));
    await within(lineOf("Logística")).findByText("Gravando…");
    release();
    await within(lineOf("Logística")).findByText(/Gravado/);
  });

  it("“Voltar todas as ações” tira de uma vez as de setor, segmento e ativo; as dos FIIs ficam, e o Desfazer regrava as mesmas", async () => {
    followSymbols(["SOLO3"]);
    const grades = [
      { scope: "sector", key: "Financeiro", grade: "unstable" },
      { scope: "segment", key: BANKS, grade: "perennial" },
      { scope: "asset", key: "FORT3", grade: "unstable" },
    ] as const;
    for (const { scope, key, grade } of [...grades, { scope: "asset", key: "SOLO3", grade: "perennial" }, { scope: "fund_segment", key: "Logística", grade: "perennial" }] as const) setSealGrade(scope, key, grade);
    const { user } = await open();
    expect(stocks()).toHaveTextContent("Você tem 3 notas em ações: 1 de setor, 1 de segmento e 1 de ativo.");
    await user.click(within(stocks()).getByRole("button", { name: "Voltar todas as ações às calculadas" }));
    await waitFor(() => expect(sealRequests.patches).toHaveLength(1));
    expect(sealRequests.patches[0]).toEqual({ grades: grades.map(({ scope, key }) => ({ scope, key, grade: null })) });
    await within(stocks()).findByText("As ações voltaram às calculadas.");
    expect(within(stocks()).queryByRole("button", { name: "Voltar todas as ações às calculadas" })).toBeNull();
    expect(pill("Logística", "Estável")).toHaveAttribute("aria-pressed", "true");
    const line = stocks().querySelector(".back-all .seal-line") as HTMLElement;
    expect(line).toHaveFocus();
    await user.click(within(line).getByRole("button", { name: "Desfazer" }));
    await waitFor(() => expect(sealRequests.patches.at(-1)).toEqual({ grades }));
    expect(await within(stocks()).findByText(/^Você tem 3 notas em ações/)).toBeInTheDocument();
  });

  it("sem nota da pessoa em ação, não há o que voltar", async () => {
    setSealGrade("fund_segment", "Logística", "perennial");
    await open();
    expect(stocks().querySelector(".back-all")).toBeNull();
  });
});

describe("Ajustes › Selo Prumo: comparar os segmentos", () => {
  const table = () => within(stocks()).getByRole("table", { name: /^Segmentos da B3 pela parte dos anos com prejuízo da operação\. Média da bolsa: 20,2%\./ });
  const names = () => [...table().querySelectorAll("tbody .segment-compare__name")].map((n) => n.firstChild?.textContent);

  it("os segmentos do maior ao menor, a média da bolsa escrita, e os da pessoa com o código", async () => {
    const { user } = await open();
    await user.click(within(stocks()).getByRole("button", { name: "Comparar segmentos" }));
    expect(within(stocks()).getByRole("heading", { level: 3 })).toHaveTextContent("Em 14 dos 35 segmentos, a operação deu prejuízo em mais anos que a média da bolsa (20,2%)");
    expect(names()).toHaveLength(35);
    expect(names().slice(0, 2)).toEqual(["Programas e Serviços", "Exploração, Refino e Distribuição"]);
    const row = within(table()).getByRole("rowheader", { name: /^Energia Elétrica/ }).closest("tr") as HTMLElement;
    expect(row).toHaveTextContent("13,9%, até a média da bolsa");
    expect(row).toHaveTextContent("ALFA4, GAMA11");
    // A cor só reforça: a barra dourada é a das linhas que escrevem o código.
    expect([...table().querySelectorAll(".loss-bar__fill.is-own")]).toHaveLength(3);
    // Siderurgia fica a um fio da média: as duas casas dizem de que lado.
    expect(within(table()).getByRole("rowheader", { name: /^Siderurgia/ }).closest("tr")).toHaveTextContent("20,24%, mais que a média da bolsa");
  });

  it("ordena pela coluna e lembra a ordem e a visão neste aparelho", async () => {
    const first = await open("ajustes/selo");
    await first.user.click(within(stocks()).getByRole("button", { name: "Comparar segmentos" }));
    await first.user.click(within(table()).getByRole("button", { name: "Segmento" }));
    await waitFor(() => expect(names()[0]).toBe("Agricultura"));
    expect(window.localStorage.getItem(VIEW_ID)).toContain("compare");
    expect(window.localStorage.getItem(STORAGE_ID)).toContain("segment");
    first.unmount();
    await open();
    expect(names()[0]).toBe("Agricultura");
  });

  it("a linha aberta tem a conta do segmento, os números de apoio e a nota da pessoa", async () => {
    const { user } = await open("ajustes/selo?secao=comparar");
    await user.click(within(table()).getByRole("button", { name: "Ver e trocar a nota de Bancos" }));
    const detail = document.getElementById(within(table()).getByRole("button", { name: "Ver e trocar a nota de Bancos" }).getAttribute("aria-controls") ?? "") as HTMLElement;
    // O histórico é de cada empresa: aqui só os dois passos do segmento.
    expect(within(within(detail).getByRole("list", { name: "Por que Estável" })).getAllByRole("listitem")).toHaveLength(2);
    expect(detail).toHaveTextContent("24 empresas na conta · não é serviço essencial · 20 ações");
    expect(detail).toHaveTextContent("Bancos: vale para 20 ações do segmento, no lugar das calculadas. O histórico de cada empresa deixa de contar.");
    await user.click(pill("Bancos", "Instável"));
    await within(lineOf("Bancos")).findByText(/Gravado · antes: calculadas/);
    const row = within(table()).getByRole("rowheader", { name: /^Bancos/ }).closest("tr");
    await waitFor(() => expect(row).toHaveTextContent("Instável, sua"));
    expect(sealRequests.patches).toEqual([{ grades: [{ scope: "segment", key: BANKS, grade: "unstable" }] }]);
  });
});

describe("Ajustes › Selo Prumo: os textos de apoio", () => {
  it("os significados no alto, as perguntas no painel dos FIIs, e o ⓘ com elas onde não estão à vista", async () => {
    const { user } = await open();
    expect(within(task()).getAllByRole("heading", { level: 3 }).map((heading) => heading.textContent)).toEqual([GRADE_ANSWERS_TITLE]);
    expect([...task().querySelectorAll("dt")].map((name) => name.textContent)).toEqual(["Estável", "Intermediário", "Instável"]);
    expect(within(funds()).getByRole("list", { name: GRADE_QUESTIONS_TITLE })).toHaveTextContent(GRADE_QUESTIONS.join(""));
    expect(within(funds()).getByText(`${GRADE_KEY} ${GRADE_OPINION}`)).toBeInTheDocument();
    expect(pill("Saúde", "Intermediário")).toHaveAccessibleDescription("o resultado varia com a economia");
    const tips = screen.getAllByRole("button", { name: GRADE_QUESTIONS_TITLE });
    expect(tips.map((tip) => tip.closest("section")?.id)).toEqual(["os-seus-ativos", "acoes-por-setor"]);
    const [first] = tips;
    if (!first) throw new Error("nenhum ⓘ");
    await user.click(first);
    const bubble = document.getElementById(first.getAttribute("aria-controls") ?? "");
    for (const [i, question] of GRADE_QUESTIONS.entries()) expect(bubble).toHaveTextContent(`${i + 1} ${question}`);
  });

  it("como a nota é calculada: a regra com a média de hoje, o acerto em tabela e o caminho para trocar", async () => {
    const { user } = await open();
    const method = screen.getByRole("region", { name: "Como a nota é calculada" });
    expect(method).toHaveTextContent("Até metade da média da bolsa (hoje, até 10,1% dos anos): Estável. Até a média (20,2%): Intermediário.");
    expect(method).toHaveTextContent(
      "Serviço essencial é aquilo em que o gasto da família muda menos que a renda, e que caiu menos que a economia nas crises de 2015–2016 e de 2020, pelas contas do IBGE.",
    );
    const rows = within(within(method).getByRole("table")).getAllByRole("row").slice(1);
    expect(rows.map((row) => [...row.children].map((cell) => cell.textContent))).toEqual([
      ["Estável", "5%", "15%"],
      ["Intermediário", "17%", "24%"],
      ["Instável", "30%", "40%"],
    ]);
    expect(method).toHaveTextContent("com 291 empresas, sem os bancos.");
    await user.click(within(method).getByRole("button", { name: "Trocar uma nota" }));
    expect(own()).toHaveFocus();
  });

  it("nenhum nome antigo, nenhum conselho e uma região viva só, nas duas visões e com linhas abertas", async () => {
    setSealGrade("sector", "Financeiro", "perennial");
    const { user } = await open(`ajustes/selo?setor=${encodeURIComponent("Financeiro")}`);
    await user.click(openAsset("FORT3"));
    await user.click(openAsset("TIJO11"));
    const check = () => {
      const main = document.querySelector("main");
      expect(main?.innerHTML).not.toMatch(/perene|nota de segmento/i);
      // Fora da busca: o estado "atenção", as perguntas sobre os clientes da empresa e os nomes de segmento da B3.
      const text = (main?.textContent ?? "").replace(/atenção|clientes continuam comprando|compressores|seguros|seguradoras/gi, "");
      expect(ADVICE.exec(text)?.[0] ?? null).toBeNull();
      expect(document.querySelectorAll(".seal-settings > [aria-live]")).toHaveLength(1);
      const ids = [...document.querySelectorAll("main [id]")].map((node) => node.id);
      expect(ids.filter((id, i) => ids.indexOf(id) !== i)).toEqual([]);
    };
    check();
    await user.click(within(stocks()).getByRole("button", { name: "Comparar segmentos" }));
    check();
  });
});

describe("Ajustes › Selo Prumo: os limites", () => {
  it("o padrão está sempre escrito; “Voltar ao padrão” só aparece quando o limite mudou", async () => {
    const { user } = await open();
    expect(screen.getByText("Padrão: 2× e 3×")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Voltar ao padrão" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Voltar todos os limites ao padrão" })).toBeNull();
    type(field(DEBT_MET), "1,5");
    leave(field(DEBT_MET));
    await waitFor(() => expect(sealRequests.patches).toEqual([{ limits: { debt_met_max: 1.5 } }]));
    await screen.findByText(/Gravado · antes: 2× e 3×/);
    await user.click(await screen.findByRole("button", { name: "Voltar ao padrão" }));
    await waitFor(() => expect(sealRequests.patches.at(-1)).toEqual({ limits: { debt_met_max: null } }));
    await waitFor(() => expect(field(DEBT_MET)).toHaveValue("2"));
    expect(screen.queryByRole("button", { name: "Voltar ao padrão" })).toBeNull();
  });

  it("par invertido não grava, diz qual falta ajustar, e os dois vão num pedido só", async () => {
    await open();
    type(field(DEBT_MET), "4");
    leave(field(DEBT_MET));
    expect(await screen.findByRole("alert")).toHaveTextContent("Falta ajustar a Atenção: ela precisa ser 4× ou mais. Só grava quando os dois combinam.");
    expect(field(DEBT_MET)).toHaveAttribute("aria-invalid", "true");
    expect(field(DEBT_MET)).toHaveAccessibleDescription(/Falta ajustar a Atenção/);
    expect(sealRequests.patches).toEqual([]);
    type(field(DEBT_CAUTION), "5");
    fireEvent.keyDown(field(DEBT_CAUTION), { key: "Enter" });
    await waitFor(() => expect(sealRequests.patches).toEqual([{ limits: { debt_met_max: 4, debt_caution_max: 5 } }]));
    await waitFor(() => expect(screen.queryByRole("alert")).toBeNull());
    expect(field(DEBT_MET)).toHaveValue("4");
  });

  it("fora da faixa diz o que cabe, sem gravar; sair sem mudar também não grava", async () => {
    await open();
    leave(field(DEBT_MET));
    type(field(DEBT_MET), "abc");
    leave(field(DEBT_MET));
    expect(await screen.findByRole("alert")).toHaveTextContent("Digite um número, ou volte ao padrão.");
    type(field(DEBT_MET), "2");
    leave(field(DEBT_MET));
    await waitFor(() => expect(screen.queryByRole("alert")).toBeNull());
    expect(sealRequests.patches).toEqual([]);
  });

  it("limites iguais: a linha de atenção diz que não é usada", async () => {
    patchSeal({ limits: { debt_met_max: 3 } });
    await open();
    expect(screen.getByText("não usada: os dois limites são iguais")).toBeInTheDocument();
  });

  it("o Desfazer volta ao limite de antes, e “todos” volta tudo de uma vez", async () => {
    patchSeal({ limits: { debt_met_max: 1, vacancy_met_max: 3 } });
    const { user } = await open();
    await user.click(screen.getByRole("button", { name: "Voltar todos os limites ao padrão" }));
    await screen.findByText(/Gravado · antes: 2 limites seus/);
    expect(sealRequests.patches.at(-1)).toEqual({ limits: { debt_met_max: null, vacancy_met_max: null } });
    await user.click(within(document.querySelector(".seal-settings__all") as HTMLElement).getByRole("button", { name: "Desfazer" }));
    await waitFor(() => expect(sealRequests.patches.at(-1)).toEqual({ limits: { debt_met_max: 1, vacancy_met_max: 3 } }));
    await waitFor(() => expect(field(DEBT_MET)).toHaveValue("1"));
  });

  it("a recusa do servidor pelo valor mostra a mensagem dele, sem tentar de novo", async () => {
    server.use(http.patch("/api/v1/seal/settings", () => HttpResponse.json({ code: "validation_failed", title: "", detail: "Os limites se inverteram.", status: 422 }, { status: 422 })));
    await open();
    type(field(DEBT_MET), "1");
    leave(field(DEBT_MET));
    const block = field(DEBT_MET).closest(".limit-block") as HTMLElement;
    await within(block).findByText("Os limites se inverteram.");
    expect(within(block).queryByRole("button", { name: "Tentar de novo" })).toBeNull();
    await waitFor(() => expect(field(DEBT_MET)).toHaveValue("2"));
  });
});

describe("Ajustes › Selo Prumo: chegar e falhar", () => {
  it.each([
    ["notas", "notas-de-estabilidade"],
    ["ativos", "os-seus-ativos"],
    ["fiis", "fiis-por-segmento"],
    ["acoes", "acoes-por-setor"],
    ["calculo", "como-a-nota-e-calculada"],
    ["limites", "limites-do-selo"],
  ])("?secao=%s põe o foco na seção", async (section, id) => {
    await open(`ajustes/selo?secao=${section}`);
    await waitFor(() => expect(document.getElementById(id)).toHaveFocus());
  });

  it("?secao=comparar abre a comparação sem mudar a visão lembrada; ?setor= força “Por setor” mesmo com a outra lembrada", async () => {
    const first = await open("ajustes/selo?secao=comparar");
    expect(within(stocks()).getByRole("button", { name: "Comparar segmentos" })).toHaveAttribute("aria-pressed", "true");
    await waitFor(() => expect(document.getElementById("acoes-por-setor")).toHaveFocus());
    expect(window.localStorage.getItem(VIEW_ID)).toBeNull();
    await first.user.click(within(stocks()).getByRole("button", { name: "Por setor" }));
    await first.user.click(within(stocks()).getByRole("button", { name: "Comparar segmentos" }));
    expect(window.localStorage.getItem(VIEW_ID)).toContain("compare");
    first.unmount();
    await open(`ajustes/selo?setor=${encodeURIComponent("Saúde")}`);
    await waitFor(() => expect(pill("Saúde", "Estável")).toHaveFocus());
    expect(within(sectorRow("Saúde")).getByRole("button", { name: "Esconder os 2 segmentos de Saúde" })).toHaveAttribute("aria-expanded", "true");
  });

  it("setor que não existe no endereço não quebra nem abre nada", async () => {
    await open("ajustes/selo?setor=Extinto");
    expect(document.querySelectorAll("[aria-expanded='true'].grade-row__toggle")).toHaveLength(0);
  });

  it("a leitura dos ativos falha: a página segue, sem contagem errada, e tenta de novo", async () => {
    failSeal({ read: true });
    const { user } = await open();
    expect(title()).toBe("As notas de estabilidade");
    expect(task()).toHaveTextContent("Não deu para carregar os seus ativos. As notas de setor e segmento estão embaixo.");
    expect(own().querySelector("h2")).toHaveTextContent(/^Os seus ativos$/);
    expect(own()).toHaveTextContent("Não deu para carregar os seus ativos.");
    expect(screen.getByRole("heading", { level: 3, name: "Todos os setores" })).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 3, name: "Todos os segmentos" })).toBeInTheDocument();
    failSeal({ read: false });
    await user.click(within(task()).getByRole("button", { name: "Tentar de novo" }));
    await waitFor(() => expect(title()).toMatch(/^Faltam 4 notas/));
  });

  it("a leitura dos ajustes falha: o porquê e a nova tentativa", async () => {
    failSeal({ settings: true });
    const { user } = renderApp("ajustes/selo");
    const panel = await screen.findByRole("region", { name: "Não consegui ler os seus ajustes do selo agora" });
    // O método é texto fixo, e sem a média da bolsa os cortes saem em palavras.
    expect(screen.getByRole("region", { name: "Como a nota é calculada" })).toHaveTextContent("Até metade da média da bolsa: Estável. Até a média: Intermediário.");
    failSeal({ settings: false });
    await user.click(within(panel).getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("region", { name: "Como sai o nível" })).toBeInTheDocument();
  });

  it("um pedido de selos por tela, com símbolos únicos, inclusive os que só têm nota própria", async () => {
    setSealGrade("asset", "BETA3", "unstable");
    followSymbols(["ITSA4", "FORT3"]);
    await open();
    expect(sealRequests.many).toHaveLength(1);
    const [asked = []] = sealRequests.many;
    expect(new Set(asked).size).toBe(asked.length);
    expect(asked).toEqual(expect.arrayContaining(["BETA3", "FORT3", "ITSA4", "KNRI11"]));
    // BETA3 não é da pessoa: o setor dele não sobe.
    expect(rowNames(stocks())[0]).toBe("Bens Industriais");
    expect(screen.queryByText(/seus?: .*BETA3/)).toBeNull();
    expect(fakeSeal("BETA3").level).toBe("not_met");
  });
});
