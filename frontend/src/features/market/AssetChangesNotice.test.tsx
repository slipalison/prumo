import { screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { describe, expect, it } from "vitest";
import { ALL_PORTFOLIOS, setScope } from "../../api/scope";
import type { AssistantChange, AssistantChangeWire } from "../../api/assistantsTypes";
import { HIDE_VALUES_KEY } from "../../lib/privacy";
import { assistantChange, changeId, setAssistantChanges } from "../../test/assistantsHandlers";
import { offending, pageTexts } from "../../test/bannedWords";
import { followSymbols, holdSymbols, setFakeCeiling, unfollowSymbols } from "../../test/marketHandlers";
import { renderApp } from "../../test/render";
import { FIRST_PORTFOLIO_ID, SECOND_PORTFOLIO_ID, useTwoPortfolios } from "../../test/scope";
import { server } from "../../test/server";
import { setStudyItems, studyEntry, addStudyEntry } from "../../test/studyListHandlers";
import { dayAtTime } from "../answers/answersStory";

/*
 * A faixa "o que o assistente mudou aqui" e o rastro do teto na Página do
 * ativo (mcp2 § 3; cenários 33 a 43 de § 6.3). A faixa conta pelo relógio do
 * aparelho (7 dias), então as mudanças levam "h horas atrás" do agora real; o
 * texto da data sai sempre no horário de Brasília.
 */

const ago = (hours: number) => new Date(Date.now() - hours * 3600 * 1000).toISOString();
const RETIREMENT = { id: FIRST_PORTFOLIO_ID, name: "Aposentadoria" };
const plain = (text: string | null | undefined) => (text ?? "").replaceAll(" ", " ");

/** c1 e c2 da demonstração: o Claude adicionou FORT3 à Aposentadoria e passou a seguir. */
function fort3Changes(): [AssistantChange, AssistantChange] {
  holdSymbols(["FORT3"]);
  followSymbols(["FORT3"]);
  setFakeCeiling("FORT3", { method: "bazin", value: null });
  const add = assistantChange({
    id: changeId(1),
    at: ago(1),
    action: "add_asset",
    portfolio: RETIREMENT,
    after: { quantity: "100", average_price: "38.50", ceiling: { method: "bazin", value: null } },
  });
  const follow = assistantChange({ id: changeId(2), at: ago(1.2) });
  setAssistantChanges([follow, add]);
  return [add, follow];
}

/** c3: o Claude trocou o teto de FAKE11 (valor próprio → Rendimento) na Aposentadoria. */
function fake11Ceiling(overrides: Partial<AssistantChange> = {}): AssistantChange {
  setFakeCeiling("FAKE11", { method: "fund_yield", value: null });
  const change = assistantChange({
    id: changeId(3),
    at: ago(3),
    action: "set_ceiling",
    symbol: "FAKE11",
    asset_class: "br_reits",
    portfolio: RETIREMENT,
    before: { method: "manual", value: 92 },
    after: { method: "fund_yield", value: null },
    ...overrides,
  });
  setAssistantChanges([change]);
  return change;
}

async function notice(symbol: string) {
  return screen.findByRole("list", { name: `Mudanças do assistente em ${symbol}` });
}

/** O elemento que precisa existir (o teste falha com o seletor no nome, não com null adiante). */
function must(element: Element | null | undefined, what: string): HTMLElement {
  if (!(element instanceof HTMLElement)) throw new Error(`sem ${what}`);
  return element;
}

/** A linha do teto do painel de referências, quando o painel terminou de chegar. */
async function ceilingRow() {
  return waitFor(() => must(document.querySelector(".ref-ceiling"), "a linha do teto"));
}

/** Espera a página e as mudanças chegarem (a faixa some quando não há linha). */
async function settled(symbol: string) {
  await screen.findByRole("heading", { level: 1, name: new RegExp(symbol) });
  await ceilingRow();
}

describe("Página do ativo: a faixa do que o assistente mudou", () => {
  it("FORT3 com duas mudanças: a mais nova primeiro, cada uma com a etiqueta e o Desfazer, entre o cabeçalho e os números", async () => {
    const [add, follow] = fort3Changes();
    renderApp("mercado/ativo/FORT3");
    const list = await notice("FORT3");
    const items = within(list).getAllByRole("listitem");
    expect(items).toHaveLength(2);
    expect(items[0]).toHaveTextContent(`O assistente adicionou FORT3 à carteira Aposentadoria em ${dayAtTime(add.at)}`);
    expect(items[1]).toHaveTextContent(`O assistente passou a seguir FORT3 em ${dayAtTime(follow.at)}`);
    for (const item of items) {
      expect(item.querySelector(".auto-answer__tag")).toHaveTextContent("via MCP · Claude");
      expect(within(item).getByRole("button", { name: /^Desfazer a mudança de FORT3/ })).toBeInTheDocument();
      // Só a frase é região viva.
      expect(item.querySelector("output")).not.toBeNull();
    }
    expect(plain(items[0]?.querySelector(".changes-notice__detail")?.textContent)).toBe("100 ações · PM R$ 38,50 · teto pelo Bazin");
    const strip = must(document.querySelector(".stat-strip"), "a faixa de números");
    const header = screen.getByRole("heading", { level: 1 });
    expect(list.compareDocumentPosition(strip) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(header.compareDocumentPosition(list) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(offending(pageTexts())).toEqual([]);
  });

  it("desfazer o seguir pela faixa: o cabeçalho volta a Seguir e a linha diz o que foi desfeito", async () => {
    fort3Changes();
    const { user } = renderApp("mercado/ativo/FORT3");
    const list = await notice("FORT3");
    expect(screen.getByRole("button", { name: "Seguindo" })).toHaveAttribute("aria-pressed", "true");
    // A segunda linha (a mais velha) é o seguir.
    const [, followRow] = within(list).getAllByRole("listitem");
    await user.click(within(must(followRow, "a linha do seguir")).getByRole("button", { name: /^Desfazer a mudança de FORT3/ }));
    expect(await screen.findByRole("button", { name: "Seguir" })).toHaveAttribute("aria-pressed", "false");
    const done = within(list).getByText("Desfeito: FORT3 saiu dos seus seguidos.");
    expect(done.tagName).toBe("OUTPUT");
    expect(within(list).getAllByRole("button", { name: /^Desfazer a mudança de FORT3/ })).toHaveLength(1);
  });

  it("desfazer a entrada na carteira pede confirmação; confirmada, o cabeçalho e o teto voltam", async () => {
    fort3Changes();
    const { user } = renderApp("mercado/ativo/FORT3");
    const list = await notice("FORT3");
    expect(screen.getByRole("link", { name: /Na sua carteira/ })).toBeInTheDocument();
    const [addRow] = within(list).getAllByRole("listitem");
    await user.click(within(must(addRow, "a linha da carteira")).getByRole("button", { name: /^Desfazer a mudança de FORT3/ }));
    const group = within(list).getByRole("group", { name: "Desfazer a entrada de FORT3 na carteira Aposentadoria" });
    await user.click(within(group).getByRole("button", { name: "Remover da carteira" }));
    expect(await within(list).findByText("Desfeito: FORT3 saiu da carteira Aposentadoria.")).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByRole("link", { name: /Na sua carteira/ })).not.toBeInTheDocument());
    await waitFor(() => expect(document.querySelector(".ref-ceiling")).toHaveTextContent(/^Teto: só para ativo da carteira/));
  });

  it("sem faixa: mais de 7 dias, desfeita antes, superada, nenhuma, ou o pedido com erro", async () => {
    const cases: AssistantChange[][] = [
      [assistantChange({ at: ago(24 * 8) })],
      [assistantChange({ at: ago(2), undone: { at: ago(1), origin: "mcp" }, can_undo: false })],
      [assistantChange({ at: ago(2), can_undo: false, blocked: "changed_later" })],
      [],
    ];
    for (const changes of cases) {
      setAssistantChanges(changes);
      const { unmount } = renderApp("mercado/ativo/FORT3");
      await settled("FORT3");
      expect(screen.queryByRole("list", { name: /^Mudanças do assistente/ })).not.toBeInTheDocument();
      unmount();
    }
    server.use(http.get("/api/v1/assistants/changes", () => HttpResponse.json({ error: "x" }, { status: 500 })));
    setAssistantChanges([assistantChange({ at: ago(1) })]);
    renderApp("mercado/ativo/FORT3");
    await settled("FORT3");
    expect(screen.queryByRole("list", { name: /^Mudanças do assistente/ })).not.toBeInTheDocument();
    expect(screen.queryByText(/Algo deu errado/)).not.toBeInTheDocument();
  });

  it("uma mudança de versão mais nova do Prumo em FORT3: a frase genérica e o motivo, sem Desfazer; a outra segue", async () => {
    const [, follow] = fort3Changes();
    const newer: AssistantChangeWire = {
      ...assistantChange({ id: changeId(9), at: ago(0.5), can_undo: false, blocked: "newer_version" }),
      action: "future_book_action",
      after: { quantity: "10", average_price: "40.00", ceiling: null },
    };
    server.use(http.get("/api/v1/assistants/changes", () => HttpResponse.json([newer, follow])));
    renderApp("mercado/ativo/FORT3");
    const list = await notice("FORT3");
    const items = within(list).getAllByRole("listitem");
    expect(items).toHaveLength(2);
    const [unknown, known] = items as [HTMLElement, HTMLElement];
    expect(unknown).toHaveTextContent(`O assistente fez uma mudança em FORT3 em ${dayAtTime(newer.at)}, por uma versão mais nova do Prumo`);
    expect(within(unknown).getByText("Não dá para desfazer: ela foi feita por uma versão mais nova do Prumo e só se desfaz nela.")).toBeInTheDocument();
    expect(within(unknown).queryByRole("button", { name: /^Desfazer/ })).not.toBeInTheDocument();
    expect(unknown.querySelector(".changes-notice__detail")).toBeNull();
    expect(within(known).getByRole("button", { name: /^Desfazer a mudança de FORT3/ })).toBeInTheDocument();
    expect(offending(pageTexts())).toEqual([]);
  });

  it("TIJO11 com lançamento depois: sem Desfazer, com o motivo e o caminho", async () => {
    holdSymbols(["TIJO11"]);
    setAssistantChanges([
      assistantChange({
        at: ago(4),
        action: "add_asset",
        symbol: "TIJO11",
        asset_class: "br_reits",
        portfolio: RETIREMENT,
        after: { quantity: "8", average_price: "58.00", ceiling: null },
        can_undo: false,
        blocked: "has_records",
      }),
    ]);
    renderApp("mercado/ativo/TIJO11");
    const list = await notice("TIJO11");
    expect(within(list).queryByRole("button", { name: /^Desfazer/ })).not.toBeInTheDocument();
    expect(within(list).getByText(/^Não dá para desfazer: TIJO11 já tem lançamento/)).toBeInTheDocument();
    expect(within(list).getByRole("link", { name: "Abrir na Carteira" })).toHaveAttribute("href", "#/carteira?ativo=TIJO11");
  });

  it("olho fechado na faixa: quantidade e PM mascarados", async () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    fort3Changes();
    renderApp("mercado/ativo/FORT3");
    const list = await notice("FORT3");
    expect(list.querySelector(".changes-notice__detail")).toHaveTextContent("•• ações · PM R$ •••• · teto pelo Bazin");
    expect(list).not.toHaveTextContent("38,50");
  });
});

describe("Página do ativo: o rastro do teto", () => {
  it("FAKE11 com o teto do assistente: Escolhido, a etiqueta e a data, e nenhum Desfazer no painel", async () => {
    fake11Ceiling();
    renderApp("mercado/ativo/FAKE11");
    await notice("FAKE11");
    const row = await ceilingRow();
    await waitFor(() => expect(row).toHaveTextContent(/Escolhido\s*via MCP · Claude · \d{2}\/\d{2}\/\d{4} \d{2}:\d{2}/));
    const refs = must(document.getElementById("referencias-de-preco"), "as referências de preço");
    expect(within(refs).queryByRole("button", { name: /^Desfazer/ })).not.toBeInTheDocument();
    expect(screen.getAllByRole("button", { name: /^Desfazer a mudança de FAKE11/ })).toHaveLength(1);
  });

  const noTrail = async () => {
    renderApp("mercado/ativo/FAKE11");
    await screen.findByRole("heading", { level: 1, name: /FAKE11/ });
    const row = await ceilingRow();
    expect(row).not.toHaveTextContent("Escolhido");
  };

  it("o rastro some com o teto superado", async () => {
    fake11Ceiling({ can_undo: false, blocked: "changed_later" });
    await noTrail();
  });

  it("o rastro some na visão Todas", async () => {
    fake11Ceiling();
    setScope(ALL_PORTFOLIOS);
    await noTrail();
  });

  it("o rastro some em outra carteira", async () => {
    useTwoPortfolios();
    fake11Ceiling();
    setScope(SECOND_PORTFOLIO_ID);
    await noTrail();
  });

  it("o teto que veio junto com o ativo não ganha o rastro", async () => {
    fort3Changes();
    renderApp("mercado/ativo/FORT3");
    await notice("FORT3");
    const row = await ceilingRow();
    await waitFor(() => expect(row).toHaveTextContent(/^Seu teto: Bazin/));
    expect(row).not.toHaveTextContent("Escolhido");
  });
});

describe("Página do ativo dos EUA: a faixa", () => {
  it("XREIT posto na lista de estudo: a frase com a classe; desfazer devolve o Pôr na lista", async () => {
    setStudyItems([]);
    addStudyEntry("XREIT", "us_reits");
    unfollowSymbols(["XREIT"]);
    const change = assistantChange({ client_name: "ChatGPT", at: ago(5), market: "us", symbol: "XREIT", asset_class: "us_reits" });
    setAssistantChanges([change]);
    const { user } = renderApp("mercado/ativo/XREIT");
    const list = await notice("XREIT");
    expect(list).toHaveTextContent(`O assistente pôs XREIT na sua lista de estudo, como REITs, em ${dayAtTime(change.at)}`);
    expect(list.querySelector(".auto-answer__tag")).toHaveTextContent("via MCP · ChatGPT");
    const panel = await screen.findByRole("region", { name: "Lista de estudo" });
    expect(await within(panel).findByRole("button", { name: "Tirar da lista de estudo" })).toBeInTheDocument();
    await user.click(within(list).getByRole("button", { name: /^Desfazer a mudança de XREIT/ }));
    expect(await within(list).findByText("Desfeito: XREIT saiu da sua lista de estudo.")).toBeInTheDocument();
    expect(await within(panel).findByRole("button", { name: "Pôr na lista de estudo" })).toBeInTheDocument();
    expect(studyEntry("XREIT")).toBeUndefined();
  });
});
