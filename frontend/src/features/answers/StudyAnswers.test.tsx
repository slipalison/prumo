import { screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { describe, expect, it } from "vitest";
import { failAnswerEvents, failAnswerWrites } from "../../test/answersFake";
import { simulateMcpAnswers } from "../../test/answersHandlers";
import { offending, pageTexts } from "../../test/bannedWords";
import { followSymbols } from "../../test/marketHandlers";
import { renderApp } from "../../test/render";
import { getDb, server } from "../../test/server";
import { setStudyItems } from "../../test/studyListHandlers";

/*
 * Responder o questionário na Página do ativo (designer.md § 2): fora da
 * carteira grava no toque, com o rastro, o Desfazer da linha e do lote, o
 * histórico e o Limpar; na carteira, o lote do assistente se desfaz daqui e a
 * resposta se dá na aba Nota. Perguntas e papéis FICTÍCIOS.
 */

const FORT3 = { market: "b3", symbol: "FORT3", assetClass: "br_stocks", followed: true, held: false, assetId: null } as const;

async function openSection(path: string) {
  const rendered = renderApp(path);
  const section = await screen.findByRole("region", { name: "Seus critérios" });
  await within(section).findByRole("group", { name: "Pergunta fictícia 1?" });
  return { ...rendered, section };
}

const question = (section: HTMLElement, n: number) => within(section).getByRole("group", { name: `Pergunta fictícia ${n}?` });
const pressed = (group: HTMLElement) =>
  within(group)
    .queryAllByRole("button", { pressed: true })
    .map((b) => b.textContent);
const lastUndo = () => getDb().requests.filter((r) => r.path === "/api/v1/market/answers/undo").at(-1)?.body as { event_id?: string; batch_id?: string } | undefined;
const writes = () => getDb().requests.filter((r) => r.method === "PUT" && r.path.includes("/answers/"));

describe("Seus critérios › fora da carteira", () => {
  it("todas as perguntas, com o que o dado diz de cada uma e a frase de antes enquanto você não responde", async () => {
    followSymbols(["FORT3"]);
    const { section } = await openSection("mercado/ativo/FORT3");
    expect(within(section).getByRole("heading", { name: "O dado público responde 2 das suas 3 perguntas ligadas de ação: 2 sim e 0 não." })).toBeInTheDocument();
    expect(within(section).getAllByRole("group", { name: /^Pergunta fictícia \d\?$/ })).toHaveLength(8);
    // A do dado vem marcada e tracejada, com a evidência; a sem dado diz o motivo; a que não se aplica, também.
    expect(pressed(question(section, 1))).toEqual(["Sim"]);
    expect(within(question(section, 1)).getByText("Automática")).toBeInTheDocument();
    expect(question(section, 1)).toHaveTextContent(/Pelo dado: Sim — ROE médio de 16,2%/);
    expect(within(question(section, 3)).getByText(/^Sem dado: .*Responda você, ou espere o dado\.$/)).toBeInTheDocument();
    expect(within(question(section, 4)).getByText(/^O dado não se aplica a FORT3: .*Só você responde\.$/)).toBeInTheDocument();
    expect(within(question(section, 5)).getByText("Só você responde.")).toBeInTheDocument();
    expect(within(section).getByText(/^Fora da sua carteira\. Esta nota é só a parte que o dado público responde/)).toBeInTheDocument();
    expect(within(section).getByRole("link", { name: "Assistentes de IA" })).toHaveAttribute("href", "#/ajustes/assistentes");
    expect(offending(pageTexts())).toEqual([]);
  });

  it("um toque grava: a pílula muda, o rastro diz de onde veio e o aviso passa a ser o das respostas guardadas", async () => {
    followSymbols(["FORT3"]);
    const { section, user } = await openSection("mercado/ativo/FORT3");
    await user.click(within(question(section, 5)).getByRole("button", { name: "Sim" }));
    expect(pressed(question(section, 5))).toEqual(["Sim"]);
    await within(question(section, 5)).findByText("Sua resposta");
    expect(within(question(section, 5)).getByText("na tela")).toBeInTheDocument();
    expect(within(question(section, 5)).getByText("agora")).toBeInTheDocument();
    expect(writes().at(-1)).toMatchObject({ path: "/api/v1/market/assets/FORT3/answers/q-s5", body: { answer: true } });
    expect(within(section).getByRole("heading", { name: "3 de 8 perguntas respondidas (1 por você, 2 pelo dado): 3 sim e 0 não." })).toBeInTheDocument();
    expect(within(section).getByText(/^Fora da sua carteira: estas respostas ficam com os seus seguidos e não entram no aporte\./)).toBeInTheDocument();
    expect(within(section).getByText("Salvo.")).toHaveAttribute("aria-live", "polite");
  });

  it("um ativo que você não segue: avisa antes e segue no primeiro toque", async () => {
    const { section, user } = await openSection("mercado/ativo/FORT3");
    expect(within(section).getByText("Ao responder, FORT3 entra nos seus seguidos: as respostas ficam guardadas lá.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Seguir" })).toBeInTheDocument();
    await user.click(within(question(section, 6)).getByRole("button", { name: "Não" }));
    expect(await screen.findByText("FORT3 entrou nos seus seguidos.")).toBeInTheDocument();
    expect(await screen.findByRole("button", { name: "Seguindo" })).toBeInTheDocument();
  });

  it("Desfazer na linha devolve a resposta de antes, e Refazer a traz de volta", async () => {
    followSymbols(["FORT3"]);
    const { section, user } = await openSection("mercado/ativo/FORT3");
    await user.click(within(question(section, 5)).getByRole("button", { name: "Sim" }));
    await user.click(await within(question(section, 5)).findByRole("button", { name: "Desfazer" }));
    expect(await within(question(section, 5)).findByText("Desfeito")).toBeInTheDocument();
    expect(pressed(question(section, 5))).toEqual([]);
    expect(typeof lastUndo()?.event_id).toBe("string");
    await user.click(within(question(section, 5)).getByRole("button", { name: "Refazer" }));
    await waitFor(() => expect(pressed(question(section, 5))).toEqual(["Sim"]));
    const history = within(section).getByRole("region", { name: /^Mudanças nas suas respostas · 3$/ });
    // O Desfazer e o Refazer são dois lotes de "desfeito" (desfazer o desfeito é refazer).
    expect(within(history).getAllByText("desfeito na tela")).toHaveLength(2);
  });

  it("não gravou: a pílula volta e a linha oferece Tentar de novo", async () => {
    followSymbols(["FORT3"]);
    failAnswerWrites(true);
    const { section, user } = await openSection("mercado/ativo/FORT3");
    await user.click(within(question(section, 7)).getByRole("button", { name: "Sim" }));
    expect(await within(question(section, 7)).findByRole("alert")).toHaveTextContent(/^Não consegui gravar a resposta agora\./);
    expect(pressed(question(section, 7))).toEqual([]);
    failAnswerWrites(false);
    await user.click(within(question(section, 7)).getByRole("button", { name: "Tentar de novo" }));
    expect(await within(question(section, 7)).findByText("Sua resposta")).toBeInTheDocument();
  });

  it("Faltam: a pergunta respondida fica no lugar, com Respondida agora, até trocar o filtro", async () => {
    followSymbols(["FORT3"]);
    const { section, user } = await openSection("mercado/ativo/FORT3");
    await user.click(within(section).getByRole("button", { name: "Faltam · 6" }));
    expect(within(section).getAllByRole("group", { name: /^Pergunta fictícia \d\?$/ })).toHaveLength(6);
    await user.click(within(question(section, 8)).getByRole("button", { name: "Não" }));
    expect(await within(question(section, 8)).findByText("Respondida agora")).toBeInTheDocument();
    expect(await within(section).findByRole("button", { name: "Faltam · 5" })).toBeInTheDocument();
    await user.click(within(section).getByRole("button", { name: "Todas · 8" }));
    await user.click(within(section).getByRole("button", { name: "Faltam · 5" }));
    expect(within(section).queryByRole("group", { name: "Pergunta fictícia 8?" })).toBeNull();
  });

  it("o lote do assistente: o aviso com a origem, as linhas novas piscam uma vez e Desfazer as 3 volta todas", async () => {
    followSymbols(["FORT3"]);
    simulateMcpAnswers(FORT3, [
      { questionId: "q-s5", answer: true },
      { questionId: "q-s6", answer: false },
      { questionId: "q-s7", answer: true },
    ], "Claude", undefined, "Motivo curto fictício.");
    const { section, user } = await openSection("mercado/ativo/FORT3");
    const notice = within(section).getByText(/^O assistente respondeu 3 perguntas de FORT3 em \d{2}\/\d{2}\/\d{4} às \d{2}:\d{2}/);
    expect(notice).toHaveTextContent(/via MCP · Claude$/);
    expect(question(section, 5).closest("li")).toHaveClass("is-flash");
    expect(question(section, 1).closest("li")).not.toHaveClass("is-flash");
    expect(within(question(section, 5)).getByText("Motivo dado pelo assistente: “Motivo curto fictício.”")).toBeInTheDocument();
    // O aviso vem antes do histórico, que oferece o mesmo Desfazer no cabeçalho do lote.
    const [undoAll] = within(section).getAllByRole("button", { name: "Desfazer as 3" });
    if (!undoAll) throw new Error("Desfazer as 3");
    await user.click(undoAll);
    // O aviso diz, e a região viva repete para o leitor de tela.
    expect(await within(section).findAllByText(/^As 3 respostas de \d{2}\/\d{2} às \d{2}:\d{2} foram desfeitas\.$/)).toHaveLength(2);
    expect(typeof lastUndo()?.batch_id).toBe("string");
    expect(pressed(question(section, 6))).toEqual([]);
    // O aviso e o lote de "desfeito" do histórico oferecem o mesmo Refazer.
    const [redo, again] = within(section).getAllByRole("button", { name: "Refazer" });
    expect(again).toBeDefined();
    if (!redo) throw new Error("Refazer");
    await user.click(redo);
    await waitFor(() => expect(pressed(question(section, 6))).toEqual(["Não"]));
  });

  it("Limpar todas pede confirmação e vira um lote do histórico, que se desfaz como os outros", async () => {
    followSymbols(["FORT3"]);
    simulateMcpAnswers(FORT3, [
      { questionId: "q-s5", answer: true },
      { questionId: "q-s6", answer: true },
    ], null);
    const { section, user } = await openSection("mercado/ativo/FORT3");
    await user.click(within(section).getByRole("button", { name: "Limpar todas as respostas de FORT3" }));
    expect(within(section).getByText("Limpar as 2 respostas de FORT3? Dá para desfazer pelo histórico.")).toBeInTheDocument();
    await user.click(within(section).getByRole("button", { name: "Limpar respostas" }));
    const history = await within(section).findByRole("region", { name: /^Mudanças nas suas respostas · 4$/ });
    expect(within(history).getByText("limpas na tela")).toBeInTheDocument();
    // Sem o nome do cliente, só "via MCP".
    expect(history).toHaveTextContent(/via MCP\s*2 respostas/);
    expect(pressed(question(section, 5))).toEqual([]);
  });

  it("EUA: responder põe o papel na lista de estudo, pela classe que a página sabe", async () => {
    setStudyItems([]);
    const { section, user } = await openSection("mercado/ativo/XMPL");
    expect(within(section).getByText("Ao responder, XMPL entra na sua lista de estudo: as respostas ficam guardadas lá.")).toBeInTheDocument();
    await user.click(within(question(section, 5)).getByRole("button", { name: "Sim" }));
    expect(await screen.findByText("XMPL entrou na sua lista de estudo.")).toBeInTheDocument();
    expect(writes().at(-1)?.path).toBe("/api/v1/market/us/XMPL/answers/q-s5?class=intl_stocks");
  });

  it("a leitura falha: diz e tenta de novo", async () => {
    let fail = true;
    server.use(http.get("/api/v1/market/assets/FORT3/answers", () => (fail ? HttpResponse.json({ code: "internal", status: 500 }, { status: 500 }) : undefined)));
    const { user } = renderApp("mercado/ativo/FORT3");
    const section = await screen.findByRole("region", { name: "Seus critérios" });
    const retry = await within(section).findByRole("button", { name: "Tentar de novo" });
    fail = false;
    await user.click(retry);
    expect(await within(section).findByRole("group", { name: "Pergunta fictícia 1?" })).toBeInTheDocument();
  });

  it("Estudar chega na seção e põe o foco nela", async () => {
    renderApp("mercado/ativo/FORT3?secao=seus-criterios");
    const section = await screen.findByRole("region", { name: "Seus critérios" });
    await within(section).findByRole("group", { name: "Pergunta fictícia 1?" });
    await waitFor(() => expect(document.activeElement).toBe(section));
  });
});

describe("Seus critérios › na carteira", () => {
  it("o lote do assistente na carteira: o aviso, o histórico e Desfazer as 2; a resposta se dá na aba Nota", async () => {
    simulateMcpAnswers({ market: "b3", symbol: "FAKE11", assetClass: "br_reits", followed: false, held: true, assetId: "a-fake11" }, [
      { questionId: "q-r3", answer: true },
      { questionId: "q-r4", answer: false },
    ], "ChatGPT");
    const { user } = renderApp("mercado/ativo/FAKE11");
    const section = await screen.findByRole("region", { name: "Seus critérios" });
    expect(await within(section).findByText(/^O assistente respondeu 2 perguntas de FAKE11 em/)).toBeInTheDocument();
    expect(within(section).getByText(/^Na sua carteira: 4 de 6 perguntas respondidas \(2 por você, 2 pelo dado\)\./)).toBeInTheDocument();
    expect(within(section).getByRole("link", { name: "Abrir na aba Nota" })).toHaveAttribute("href", "#/carteira?ativo=FAKE11&aba=nota");
    // Na carteira não há pílula aqui: a nota muda o aporte e se responde na aba Nota.
    expect(within(section).queryAllByRole("button", { name: "Sim" })).toHaveLength(0);
    const history = within(section).getByRole("region", { name: /^Mudanças nas suas respostas · 2$/ });
    expect(within(history).getByText("na carteira")).toBeInTheDocument();
    const [undoAll] = within(section).getAllByRole("button", { name: "Desfazer as 2" });
    if (!undoAll) throw new Error("Desfazer as 2");
    await user.click(undoAll);
    expect(await within(section).findAllByText(/^As 2 respostas de .* foram desfeitas\.$/)).toHaveLength(2);
    expect(within(section).getByText(/^Na sua carteira: 2 de 6 perguntas respondidas \(2 pelo dado\)\./)).toBeInTheDocument();
  });
});

describe("Seus critérios › adicionar à carteira", () => {
  it("o cadastro leva as respostas de estudo por padrão, com a nota que o ativo teria", async () => {
    followSymbols(["FORT3"]);
    simulateMcpAnswers(FORT3, [
      { questionId: "q-s5", answer: true },
      { questionId: "q-s6", answer: true },
    ], "Claude");
    const { section, user } = await openSection("mercado/ativo/FORT3");
    await user.click(within(section).getByRole("button", { name: "Adicionar à carteira" }));
    const sheet = await screen.findByRole("dialog", { name: "Novo ativo" });
    const bring = await within(sheet).findByRole("switch", { name: /^Levar as minhas 2 respostas do questionário/ });
    expect(bring).toBeChecked();
    expect(within(sheet).getByText(/^Com elas, FORT3 entra com nota \+4 e já recebe aporte pela nota\./)).toBeInTheDocument();
    await user.click(within(sheet).getByRole("button", { name: "Adicionar à carteira" }));
    expect(await screen.findByText("FORT3 entrou na carteira com as suas 2 respostas.")).toBeInTheDocument();
    const created = getDb().requests.filter((r) => r.method === "POST" && r.path === "/api/v1/assets").at(-1);
    expect(created?.body).toMatchObject({ symbol: "FORT3", bring_study_answers: true });
  });

  it("desligado, o ativo entra sem as respostas", async () => {
    followSymbols(["FORT3"]);
    simulateMcpAnswers(FORT3, [{ questionId: "q-s5", answer: false }], "Claude");
    const { section, user } = await openSection("mercado/ativo/FORT3");
    await user.click(within(section).getByRole("button", { name: "Adicionar à carteira" }));
    const sheet = await screen.findByRole("dialog", { name: "Novo ativo" });
    await user.click(await within(sheet).findByRole("switch", { name: /^Levar a minha resposta do questionário/ }));
    await user.click(within(sheet).getByRole("button", { name: "Adicionar à carteira" }));
    expect(await screen.findByText("FORT3 entrou na carteira.")).toBeInTheDocument();
    const created = getDb().requests.filter((r) => r.method === "POST" && r.path === "/api/v1/assets").at(-1);
    expect(created?.body).not.toHaveProperty("bring_study_answers");
  });
});

describe("Aba Nota › lote do assistente", () => {
  it("as respostas do assistente levam a etiqueta, e o lote se desfaz dali, só sem rascunho por salvar", async () => {
    // KNRI11 tem tudo Sim na carteira fictícia: o assistente muda duas para Não.
    simulateMcpAnswers({ market: "b3", symbol: "KNRI11", assetClass: "br_reits", followed: false, held: true, assetId: "a-knri" }, [
      { questionId: "r3", answer: false },
      { questionId: "r4", answer: false },
    ], "ChatGPT");
    const { user } = renderApp("carteira?ativo=KNRI11&aba=nota");
    const dialog = await screen.findByRole("dialog", { name: "KNRI11" });
    expect(await within(dialog).findByText(/^O assistente respondeu 2 perguntas de KNRI11 em/)).toBeInTheDocument();
    const r3 = within(dialog).getByRole("group", { name: "Os imóveis são modernos e sem reformas pesadas pela frente?" });
    expect(r3).toHaveTextContent(/via MCP · ChatGPT/);
    expect(pressed(r3)).toEqual(["Não"]);
    // Com uma resposta mudada no rascunho, o Desfazer espera (desfazer apagaria o que a pessoa mudou).
    await user.click(within(r3).getByRole("button", { name: "Sim" }));
    const [undoAll] = within(dialog).getAllByRole("button", { name: "Desfazer as 2" });
    if (!undoAll) throw new Error("Desfazer as 2");
    expect(undoAll).toBeDisabled();
    expect(within(dialog).getByText("Salve ou desfaça as respostas mudadas antes de desfazer as do assistente.")).toBeInTheDocument();
    await user.click(within(r3).getByRole("button", { name: "Não" }));
    expect(undoAll).toBeEnabled();
    await user.click(undoAll);
    expect(await within(dialog).findAllByText(/^As 2 respostas de .* foram desfeitas\.$/)).not.toHaveLength(0);
    await waitFor(() => expect(pressed(r3)).toEqual(["Sim"]));
    expect(getDb().assets.find((a) => a.id === "a-knri")?.answers).toMatchObject({ r3: true, r4: true });
  });
});

describe("Seus critérios › ordenar o histórico", () => {
  const eventsAsked = () => getDb().requests.filter((r) => r.path.includes("/answers/events"));

  it("abre da mais nova sem pedir nada; Mais antigo primeiro pede ao servidor, diz o recorte e lembra", async () => {
    followSymbols(["FORT3"]);
    simulateMcpAnswers(FORT3, [{ questionId: "q-s5", answer: true }], "Claude", new Date(Date.now() - 7200_000).toISOString());
    simulateMcpAnswers(FORT3, [{ questionId: "q-s6", answer: false }], "ChatGPT", new Date(Date.now() - 3600_000).toISOString());
    const { section, user } = await openSection("mercado/ativo/FORT3");
    const history = within(section).getByRole("region", { name: /^Mudanças nas suas respostas · 2$/ });
    const origins = () => within(history).getAllByText(/^via MCP · (Claude|ChatGPT)$/).map((node) => node.textContent);
    // A primeira leitura veio com o questionário: a mais nova primeiro, sem rota própria.
    expect(origins()).toEqual(["via MCP · ChatGPT", "via MCP · Claude"]);
    expect(within(history).getByText("2 mudanças, da mais nova para a mais velha")).toBeInTheDocument();
    expect(within(history).getByText("Ordenar por data")).toBeInTheDocument();
    expect(eventsAsked()).toHaveLength(0);
    await user.click(within(history).getByRole("button", { name: "Sentido: Mais recente primeiro" }));
    await waitFor(() => expect(origins()).toEqual(["via MCP · Claude", "via MCP · ChatGPT"]));
    expect(eventsAsked().at(-1)?.path).toBe("/api/v1/market/assets/FORT3/answers/events?direction=asc");
    expect(within(history).getByText("2 mudanças, da mais velha para a mais nova")).toBeInTheDocument();
    expect(localStorage.getItem("prumo.sort.v1.ativo.respostas-historico")).toBe('{"by":"at","dir":"asc"}');
    // As perguntas não mudam de lugar: a ordem é só do histórico.
    expect(within(section).getAllByRole("group", { name: /^Pergunta fictícia \d\?$/ })[0]).toHaveAccessibleName("Pergunta fictícia 1?");
  });

  it("o servidor falha: o histórico fica, o sentido volta e Tentar de novo aplica", async () => {
    followSymbols(["FORT3"]);
    simulateMcpAnswers(FORT3, [{ questionId: "q-s5", answer: true }], "Claude", new Date(Date.now() - 7200_000).toISOString());
    simulateMcpAnswers(FORT3, [{ questionId: "q-s6", answer: false }], "ChatGPT", new Date(Date.now() - 3600_000).toISOString());
    failAnswerEvents(true);
    const { section, user } = await openSection("mercado/ativo/FORT3");
    const history = within(section).getByRole("region", { name: /^Mudanças nas suas respostas · 2$/ });
    await user.click(within(history).getByRole("button", { name: "Sentido: Mais recente primeiro" }));
    expect(await within(history).findByText("Não deu para ordenar agora.")).toBeInTheDocument();
    expect(within(history).getByRole("button", { name: "Sentido: Mais recente primeiro" })).toBeInTheDocument();
    expect(within(history).getAllByText(/^via MCP · /).map((node) => node.textContent)).toEqual(["via MCP · ChatGPT", "via MCP · Claude"]);
    expect(localStorage.getItem("prumo.sort.v1.ativo.respostas-historico")).toBeNull();
    failAnswerEvents(false);
    await user.click(within(history).getByRole("button", { name: "Tentar de novo" }));
    expect(await within(history).findByRole("button", { name: "Sentido: Mais antigo primeiro" })).toBeInTheDocument();
  });

  it("EUA: a rota leva a classe e o sentido", async () => {
    const US = { market: "us", symbol: "XMPL", assetClass: "intl_stocks", followed: true, held: false, assetId: null } as const;
    setStudyItems([]);
    simulateMcpAnswers(US, [{ questionId: "q-s1", answer: true }], "Claude", new Date(Date.now() - 7200_000).toISOString());
    simulateMcpAnswers(US, [{ questionId: "q-s2", answer: true }], "Claude", new Date(Date.now() - 3600_000).toISOString());
    const status = await fetch("/api/v1/market/us/XMPL/answers/events?class=intl_stocks&direction=asc");
    expect(status.status).toBe(200);
    const body = (await status.json()) as { events: { question_id: string }[]; events_total: number };
    expect(body.events.map((event) => event.question_id)).toEqual(["q-s1", "q-s2"]);
    expect(body.events_total).toBe(2);
    expect((await fetch("/api/v1/market/us/XMPL/answers/events?class=intl_stocks&sort=when")).status).toBe(422);
  });
});
