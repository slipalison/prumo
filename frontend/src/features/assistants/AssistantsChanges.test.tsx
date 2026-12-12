import { screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { describe, expect, it } from "vitest";
import type { AssistantChangeWire, AssistantsActivityWire } from "../../api/assistantsTypes";
import { demoChanges } from "../../demo/demoAssistants";
import { HIDE_VALUES_KEY } from "../../lib/privacy";
import { simulateMcpAnswers } from "../../test/answersHandlers";
import {
  assistantChange,
  assistantChanges,
  assistantClient,
  changeId,
  setAssistantAccesses,
  setAssistantChanges,
  setAssistantClients,
  setAssistantsAccess,
  setAssistantsNow,
} from "../../test/assistantsHandlers";
import { offending } from "../../test/bannedWords";
import { followSymbols, marketSymbolState } from "../../test/marketHandlers";
import { renderApp } from "../../test/render";
import { server } from "../../test/server";

/*
 * Ajustes › Assistentes de IA no MCP 2 (mcp2 § 2; cenários 13 a 32 de § 6.2):
 * o que ligar abre, as três listas, a visão Mudanças com o Desfazer e as
 * ferramentas novas em Todos os acessos. O agora é fixo, com fuso explícito:
 * as datas saem no horário de Brasília em qualquer fuso do processo.
 */

const NOW = new Date("2026-12-10T14:32:00-03:00");
const hoursAgo = (hours: number) => new Date(NOW.getTime() - hours * 3600 * 1000).toISOString();
const FORT3 = { market: "b3", symbol: "FORT3", assetClass: "br_stocks", followed: true, held: false, assetId: null } as const;
const plain = (text: string | null) => (text ?? "").replaceAll(" ", " ");

function seed({ changes = demoChanges(hoursAgo) }: { changes?: ReturnType<typeof demoChanges> } = {}) {
  setAssistantsAccess(true);
  setAssistantsNow(() => NOW);
  setAssistantClients([assistantClient(), assistantClient({ id: "oauth:chatgpt-ficticio", name: "ChatGPT" })]);
  setAssistantChanges(changes);
}

/** Cinco respostas do Claude em FORT3, duas horas antes do agora fixo. */
function fiveAnswers() {
  simulateMcpAnswers(
    FORT3,
    ["q-s1", "q-s2", "q-s3", "q-s4", "q-s5"].map((questionId) => ({ questionId, answer: true })),
    "Claude",
    hoursAgo(2),
  );
}

async function open() {
  const rendered = renderApp("ajustes/assistentes");
  await screen.findByRole("heading", { level: 1, name: "Assistentes de IA" });
  const access = await screen.findByRole("region", { name: "Acesso" });
  return { ...rendered, access };
}

/** Abre a visão Mudanças e devolve o painel (o nome da região é o título). */
async function openChanges(user: Awaited<ReturnType<typeof open>>["user"]) {
  await user.click(await screen.findByRole("button", { name: /^Mudanças · \d+$/ }));
  return screen.findByRole("region", { name: /mudanças? via MCP|Nenhuma mudança via MCP/ });
}

/** A região viva dos Desfazer do painel; o `<output>` do "Ordenar por" é outra, a que anuncia a ordem. */
function undoLive(panel: HTMLElement) {
  return Array.from(panel.querySelectorAll("output.sr-only")).find((output) => !output.closest(".sort-bar")) ?? null;
}

function rowOf(panel: HTMLElement, symbol: string, when: string) {
  const list = within(panel).getByRole("list", { name: "Mudanças dos assistentes" });
  const row = within(list)
    .getAllByRole("listitem")
    .find((item) => item.textContent?.includes(when) && within(item).queryByRole("link", { name: symbol }));
  if (!row) throw new Error(`sem a linha de ${symbol} em ${when}`);
  return row;
}

describe("Assistentes de IA: o que ligar abre", () => {
  it("desligado, o parágrafo diz o que o assistente passa a ler e descreve o único botão principal", async () => {
    const { access } = await open();
    const button = within(access).getByRole("button", { name: "Ligar o acesso dos assistentes" });
    for (const words of ["carteira com valores", "preço médio", "aportes", "proventos recebidos", "impostos", "empresa que oferece o assistente"]) {
      expect(within(access).getByText((_, el) => el?.tagName === "P" && (el.textContent ?? "").includes(words))).toBeVisible();
    }
    expect(button).toHaveAccessibleDescription(/carteira com valores/);
    expect(access.querySelectorAll(".btn--primary")).toHaveLength(1);
    expect(button).toHaveClass("btn--primary");
  });

  it("ligar não abre diálogo, e o parágrafo vira o do estado ligado", async () => {
    const { user, access } = await open();
    await user.click(within(access).getByRole("button", { name: "Ligar o acesso dos assistentes" }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(await within(access).findByText(/^Ligado desde/)).toBeInTheDocument();
    expect(within(access).getByText(/Atividade › Mudanças/)).toBeInTheDocument();
  });

  it("o ⓘ do cabeçalho cita a carteira com valores, sem “nunca vê”", async () => {
    const { user } = await open();
    await user.click(screen.getByRole("button", { name: "O que é um assistente com MCP" }));
    const tip = (await screen.findAllByRole("status")).find((el) => el.textContent?.includes("Model Context Protocol"));
    expect(tip).toHaveTextContent(/carteira com valores/);
    expect(tip).not.toHaveTextContent(/nunca vê/);
  });

  it("três listas com título, e o rodapé com o limite do servidor", async () => {
    await open();
    const can = screen.getByRole("region", { name: "O que o assistente pode e não pode fazer" });
    expect(within(can).getAllByRole("heading", { level: 3 }).map((h) => h.textContent)).toEqual(["Pode ler", "Pode mudar, com Desfazer", "Não pode"]);
    const read = within(can).getByRole("region", { name: "Pode ler" });
    const change = within(can).getByRole("region", { name: "Pode mudar, com Desfazer" });
    const no = within(can).getByRole("region", { name: "Não pode" });
    expect(within(read).getAllByRole("listitem")).toHaveLength(4);
    expect(within(change).getAllByRole("listitem")).toHaveLength(5);
    expect(within(no).getByText("Registrar compras, vendas, aportes ou proventos.")).toBeInTheDocument();
    expect(within(can).getByText(/gravações por minuto, somando respostas e mudanças/)).toBeInTheDocument();
  });
});

describe("Assistentes de IA: a visão Mudanças", () => {
  it("cada opção leva a conta do período; Mudanças lista da mais nova e fica escolhida ao voltar", async () => {
    seed();
    fiveAnswers();
    const { user, unmount } = await open();
    expect(await screen.findByRole("button", { name: "Respostas · 5" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Mudanças · 11" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /^Todos os acessos · \d+$/ })).toBeInTheDocument();
    const panel = await openChanges(user);
    expect(panel).toHaveAccessibleName("11 mudanças via MCP nos últimos 7 dias");
    const links = within(within(panel).getByRole("list", { name: "Mudanças dos assistentes" })).getAllByRole("link", { name: /^[A-Z0-9]+$/ });
    expect(links.map((link) => link.textContent)).toEqual(["FORT3", "FORT3", "FAKE11", "XREIT", "HOLD4", "BETA3", "XETF", "NOVA3", "TIJO11", "DELT3", "FAKE11"]);
    unmount();
    await open();
    expect(await screen.findByRole("button", { name: "Mudanças · 11" })).toHaveAttribute("aria-pressed", "true");
  });

  it("a entrada na carteira e o teto: quando, quem, o link do ativo e a frase", async () => {
    seed();
    const { user } = await open();
    const panel = await openChanges(user);
    const add = rowOf(panel, "FORT3", "10/12/2026 13:32");
    expect(add.querySelector(".auto-answer__tag")).toHaveTextContent("via MCP · Claude");
    expect(within(add).getByRole("link", { name: "FORT3" })).toHaveAttribute("href", "#/mercado/ativo/FORT3");
    expect(plain(within(add).getByText(/^Entrou na carteira/).closest("p")?.textContent ?? null)).toBe(
      "Entrou na carteira Aposentadoria (Ações Nacionais): 100 ações · PM R$ 38,50 · teto pelo Bazin.",
    );
    const ceiling = rowOf(panel, "FAKE11", "10/12/2026 11:32");
    expect(plain(within(ceiling).getByText(/^Teto na carteira/).closest("p")?.textContent ?? null)).toBe(
      "Teto na carteira Aposentadoria: Valor próprio · R$ 92,00 → Rendimento",
    );
    expect(within(ceiling).getByText("Rendimento").closest("b")).not.toBeNull();
    expect(within(ceiling).getByRole("link", { name: "FAKE11" })).toHaveAttribute("href", "#/mercado/ativo/FAKE11?secao=referencias-de-preco");
  });

  it("desfazer um seguir: a linha passa a desfeita por você, sem botão, e o anúncio sai num output", async () => {
    seed();
    followSymbols(["HOLD4"]);
    const { user } = await open();
    const panel = await openChanges(user);
    await user.click(within(rowOf(panel, "HOLD4", "09/12/2026")).getByRole("button", { name: /^Desfazer a mudança de HOLD4/ }));
    await waitFor(() => expect(within(rowOf(panel, "HOLD4", "09/12/2026")).getByText(/^desfeita por você em \d{2}\/\d{2} às \d{2}:\d{2}$/)).toBeInTheDocument());
    expect(within(rowOf(panel, "HOLD4", "09/12/2026")).queryByRole("button")).not.toBeInTheDocument();
    const live = undoLive(panel);
    expect(live).toHaveTextContent("Desfeito: HOLD4 saiu dos seus seguidos.");
    expect(marketSymbolState("HOLD4").followed).toBe(false);
  });

  it("desfazer a entrada na carteira pede confirmação; Cancelar devolve o foco, Remover desfaz", async () => {
    seed();
    const { user } = await open();
    const panel = await openChanges(user);
    const trigger = within(rowOf(panel, "FORT3", "10/12/2026 13:32")).getByRole("button", { name: "Desfazer a mudança de FORT3 de 10/12 às 13:32" });
    await user.click(trigger);
    const group = within(panel).getByRole("group", { name: "Desfazer a entrada de FORT3 na carteira Aposentadoria" });
    expect(group).toHaveTextContent("Desfazer remove FORT3 da carteira Aposentadoria, com a quantidade e o preço médio que o assistente pôs.");
    expect(within(group).getByRole("button", { name: "Remover da carteira" })).toHaveFocus();
    await user.click(within(group).getByRole("button", { name: "Cancelar" }));
    expect(within(panel).queryByRole("group", { name: /^Desfazer a entrada/ })).not.toBeInTheDocument();
    expect(within(rowOf(panel, "FORT3", "10/12/2026 13:32")).getByRole("button", { name: /^Desfazer a mudança de FORT3/ })).toHaveFocus();
    await user.click(within(rowOf(panel, "FORT3", "10/12/2026 13:32")).getByRole("button", { name: /^Desfazer a mudança de FORT3/ }));
    await user.click(within(panel).getByRole("button", { name: "Remover da carteira" }));
    await waitFor(() => expect(undoLive(panel)).toHaveTextContent("Desfeito: FORT3 saiu da carteira Aposentadoria."));
  });

  it("corrida: o servidor diz que já tem lançamento; a linha passa ao bloqueio com o link", async () => {
    seed();
    server.use(
      http.post("/api/v1/assistants/changes/:id/undo", ({ params }) => {
        const change = assistantChanges().find((c) => c.id === String(params.id));
        if (!change) return HttpResponse.json({}, { status: 404 });
        Object.assign(change, { can_undo: false, blocked: "has_records" });
        return HttpResponse.json({ undone: false, reason: "has_records", change });
      }),
    );
    const { user } = await open();
    const panel = await openChanges(user);
    await user.click(within(rowOf(panel, "FORT3", "10/12/2026 13:32")).getByRole("button", { name: /^Desfazer a mudança de FORT3/ }));
    await user.click(within(panel).getByRole("button", { name: "Remover da carteira" }));
    await waitFor(() => expect(undoLive(panel)?.textContent).toMatch(/^Não deu para desfazer:/));
    const row = rowOf(panel, "FORT3", "10/12/2026 13:32");
    expect(await within(row).findByRole("link", { name: "Abrir na Carteira" })).toHaveAttribute("href", "#/carteira?ativo=FORT3");
  });

  it("já desfeita pelo assistente, vindo do servidor: o anúncio diz quem e quando", async () => {
    seed();
    server.use(
      http.post("/api/v1/assistants/changes/:id/undo", ({ params }) => {
        const change = assistantChanges().find((c) => c.id === String(params.id));
        if (!change) return HttpResponse.json({}, { status: 404 });
        Object.assign(change, { can_undo: false, undone: { at: "2026-12-10T14:40:00-03:00", origin: "mcp" } });
        return HttpResponse.json({ undone: false, reason: "already_undone", change });
      }),
    );
    const { user } = await open();
    const panel = await openChanges(user);
    await user.click(within(rowOf(panel, "BETA3", "09/12/2026")).getByRole("button", { name: /^Desfazer a mudança de BETA3/ }));
    await waitFor(() => expect(undoLive(panel)).toHaveTextContent("Já estava desfeita, pelo assistente em 10/12 às 14:40."));
  });

  it("os bloqueios da semente, sem botão; desfeita pelo assistente; carteira apagada", async () => {
    seed({
      changes: [
        ...demoChanges(hoursAgo),
        assistantChange({
          id: changeId(12),
          at: hoursAgo(10),
          action: "add_asset",
          symbol: "HASH11",
          asset_class: "br_reits",
          portfolio: null,
          after: { quantity: "4", average_price: null, ceiling: null },
          can_undo: false,
        }),
      ],
    });
    const { user } = await open();
    const panel = await openChanges(user);
    const tijo = rowOf(panel, "TIJO11", "06/12/2026");
    expect(within(tijo).queryByRole("button")).not.toBeInTheDocument();
    expect(within(tijo).getByText(/^Não dá para desfazer: TIJO11 já tem lançamento/)).toBeInTheDocument();
    expect(within(tijo).getByRole("link", { name: "Abrir na Carteira" })).toHaveAttribute("href", "#/carteira?ativo=TIJO11");
    const delt = rowOf(panel, "DELT3", "05/12/2026");
    expect(within(delt).getByRole("link", { name: "Abrir Seguidos" })).toHaveAttribute("href", "#/mercado/seguidos");
    const old = rowOf(panel, "FAKE11", "04/12/2026");
    expect(within(old).getByText("Não dá para desfazer: o teto já mudou depois, e o de agora fica.")).toBeInTheDocument();
    expect(within(rowOf(panel, "NOVA3", "07/12/2026")).getByText(/^desfeita pelo assistente em 07\/12 às/)).toBeInTheDocument();
    expect(rowOf(panel, "HASH11", "10/12/2026").querySelector(".answer-history__changes")).toHaveTextContent(
      /^Entrou numa carteira já apagada \(Fundos Imobiliários\): 4 cotas · sem PM · sem teto\.$/,
    );
  });

  it("com o olho fechado, carteira e teto sem nenhum valor", async () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    seed();
    const { user } = await open();
    const panel = await openChanges(user);
    expect(plain(within(rowOf(panel, "FORT3", "10/12/2026 13:32")).getByText(/^Entrou na carteira/).closest("p")?.textContent ?? null)).toContain(
      "•• ações · PM R$ ••••",
    );
    expect(panel).not.toHaveTextContent("38,50");
    expect(panel).not.toHaveTextContent("92,00");
  });

  it("vazia: o título do período e o texto do que vem; Respostas vazia não diz nada de acessos", async () => {
    seed({ changes: [] });
    setAssistantAccesses([{ at: hoursAgo(1), client_name: "Claude", tool: "get_portfolio", market: null, symbol: null, outcome: "ok", count: null }]);
    const { user } = await open();
    expect(await screen.findByText(/o lote aparece aqui/)).toBeInTheDocument();
    expect(screen.queryByText(/Nenhum acesso de assistente/)).not.toBeInTheDocument();
    const panel = await openChanges(user);
    expect(panel).toHaveAccessibleName("Nenhuma mudança via MCP nos últimos 7 dias");
    expect(within(panel).getByText(/a mudança aparece aqui, com Desfazer/)).toBeInTheDocument();
  });

  it("mudanças de uma versão mais nova do Prumo: texto genérico, sem Desfazer, e o resto da lista segue", async () => {
    seed();
    const newer = (overrides: Partial<AssistantChangeWire>): AssistantChangeWire => ({
      ...assistantChange({ can_undo: false, blocked: "newer_version" }),
      action: "future_wallet_action",
      ...overrides,
    });
    const changes: AssistantChangeWire[] = [
      newer({ id: changeId(40), at: hoursAgo(1), market: null, symbol: null, after: { quantity: "1", average_price: null, ceiling: null } }),
      newer({ id: changeId(41), at: hoursAgo(2), action: "future_book_action", market: "b3", symbol: "FORT3" }),
      assistantChange({ id: changeId(42), at: hoursAgo(3), symbol: "HOLD4" }),
    ];
    const count = { answers: 0, assets: 0, accesses: 0, changes: changes.length, batches: 0 };
    server.use(
      http.get("/api/v1/assistants/activity", ({ request }) => {
        const query = new URL(request.url).searchParams;
        const view = query.get("view") === "changes" ? "changes" : "answers";
        const body: AssistantsActivityWire = {
          period: "7d",
          view,
          counts: { "7d": count, "30d": count, all: count },
          batches: [],
          accesses: [],
          changes: view === "changes" ? changes : [],
        };
        return HttpResponse.json(body);
      }),
    );
    const { user } = await open();
    const panel = await openChanges(user);
    const list = within(panel).getByRole("list", { name: "Mudanças dos assistentes" });
    const items = within(list).getAllByRole("listitem");
    expect(items).toHaveLength(3);
    const [noAsset, onAsset, follow] = items as [HTMLElement, HTMLElement, HTMLElement];
    const reason = "Não dá para desfazer: ela foi feita por uma versão mais nova do Prumo e só se desfaz nela.";
    for (const item of [noAsset, onAsset]) {
      expect(within(item).getByText("Mudança feita por uma versão mais nova do Prumo.")).toBeInTheDocument();
      expect(within(item).getByText(reason)).toBeInTheDocument();
      expect(within(item).queryByRole("button", { name: /^Desfazer/ })).not.toBeInTheDocument();
    }
    // Sem ativo, sem link; com ativo, o link de sempre.
    expect(within(noAsset).getByText("Sem ativo")).toBeInTheDocument();
    expect(within(noAsset).queryByRole("link")).not.toBeInTheDocument();
    expect(within(onAsset).getByRole("link", { name: "FORT3" })).toHaveAttribute("href", "#/mercado/ativo/FORT3");
    expect(within(follow).getByRole("button", { name: /^Desfazer a mudança de HOLD4/ })).toBeInTheDocument();
    expect(offending([panel.textContent ?? ""])).toEqual([]);
  });

  it("falha de rede no Desfazer: toast de erro, e a linha fica como estava", async () => {
    seed();
    server.use(http.post("/api/v1/assistants/changes/:id/undo", () => HttpResponse.error()));
    const { user } = await open();
    const panel = await openChanges(user);
    await user.click(within(rowOf(panel, "BETA3", "09/12/2026")).getByRole("button", { name: /^Desfazer a mudança de BETA3/ }));
    await waitFor(() => expect(document.querySelector(".toast--error")).not.toBeNull());
    expect(within(rowOf(panel, "BETA3", "09/12/2026")).getByRole("button", { name: /^Desfazer a mudança de BETA3/ })).toBeInTheDocument();
  });
});

describe("Assistentes de IA: resumo, acessos e carregamento", () => {
  it("o resumo do topo soma respostas e mudanças dos 7 dias", async () => {
    seed();
    fiveAnswers();
    await open();
    expect(await screen.findByText("2 assistentes já entraram (Claude e ChatGPT); 5 respostas e 11 mudanças via MCP nos últimos 7 dias.")).toBeInTheDocument();
  });

  it("Todos os acessos: as ferramentas novas em frase e a recusa em palavra; o desconhecido pelo nome", async () => {
    seed();
    setAssistantAccesses([
      { at: hoursAgo(0.9), client_name: "Claude", tool: "get_portfolio", market: null, symbol: null, outcome: "ok", count: null },
      { at: hoursAgo(1), client_name: "Claude", tool: "screen_assets", market: null, symbol: null, outcome: "ok", count: null },
      { at: hoursAgo(1.1), client_name: "Claude", tool: "follow_asset", market: "b3", symbol: "FORT3", outcome: "ok", count: null },
      { at: hoursAgo(1.2), client_name: "ChatGPT", tool: "follow_asset", market: "us", symbol: "XREIT", outcome: "ok", count: null },
      { at: hoursAgo(1.3), client_name: "Claude", tool: "set_ceiling", market: "b3", symbol: "FAKE11", outcome: "ok", count: null },
      { at: hoursAgo(1.4), client_name: "Claude", tool: "add_to_portfolio", market: "b3", symbol: "FORT3", outcome: "refused_ambiguous", count: null },
      { at: hoursAgo(1.5), client_name: "Claude", tool: "ferramenta_nova", market: null, symbol: null, outcome: "codigo_novo", count: null },
    ]);
    const { user } = await open();
    await user.click(await screen.findByRole("button", { name: /^Todos os acessos/ }));
    const panel = await screen.findByRole("region", { name: "7 acessos de assistentes nos últimos 7 dias" });
    for (const text of ["Leu a carteira", "Usou o Rastreador", "Seguiu FORT3", "Pôs XREIT na lista de estudo", "Mudou o teto de FAKE11", "Pediu para adicionar FORT3 a uma carteira"]) {
      expect(await within(panel).findByText(text)).toBeInTheDocument();
    }
    const refused = within(panel).getByText("Recusado: faltou dizer qual carteira");
    expect(refused.closest("td")?.querySelector("svg")).not.toBeNull();
    expect(within(panel).getByText("Pediu ferramenta_nova")).toBeInTheDocument();
    expect(within(panel).getByText("Resultado: codigo_novo")).toBeInTheDocument();
    expect(offending([panel.textContent ?? ""])).toEqual([]);
  });

  it("enquanto carrega, nem as opções nem os chips mostram “· 0”", async () => {
    seed();
    let release: () => void = () => undefined;
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    server.use(
      http.get("/api/v1/assistants/activity", async () => {
        await gate;
        return HttpResponse.json({}, { status: 503 });
      }),
    );
    await open();
    expect(screen.getByRole("button", { name: "Mudanças" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "7 dias" })).toBeInTheDocument();
    expect(screen.queryByText(/· 0/)).not.toBeInTheDocument();
    release();
  });
});
