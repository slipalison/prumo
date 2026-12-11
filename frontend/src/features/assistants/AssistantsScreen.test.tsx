import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { simulateMcpAnswers } from "../../test/answersHandlers";
import {
  assistantClient,
  assistantsServerOff,
  FAKE_MCP_URL,
  setAssistantAccesses,
  setAssistantClients,
  setAssistantsAccess,
} from "../../test/assistantsHandlers";
import { renderApp } from "../../test/render";

const FORT3 = { market: "b3", symbol: "FORT3", assetClass: "br_stocks", followed: true, held: false, assetId: null } as const;

function useClipboard() {
  const writeText = vi.fn(() => Promise.resolve());
  Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
  return writeText;
}

async function open() {
  const rendered = renderApp("ajustes/assistentes");
  await screen.findByRole("heading", { level: 1, name: "Assistentes de IA" });
  const access = await screen.findByRole("region", { name: "Acesso" });
  return { ...rendered, access };
}

describe("Assistentes de IA: o acesso", () => {
  it("tem nome na navegação de Ajustes e abre pela rota própria", async () => {
    renderApp("ajustes/assistentes");
    expect(await screen.findByRole("heading", { level: 1, name: "Assistentes de IA" })).toBeInTheDocument();
    expect(screen.getAllByRole("link", { name: /Assistentes de IA/ }).length).toBeGreaterThan(0);
  });

  it("liga, desliga com Desfazer na própria linha, e o resumo acompanha", async () => {
    const { user, access } = await open();
    expect(screen.getByText("Nenhum assistente pode entrar agora: o acesso está desligado.")).toBeInTheDocument();
    expect(within(access).getByText("Desligado.")).toBeInTheDocument();
    // O endereço aparece mesmo desligado: dá para preparar o assistente antes de ligar.
    expect(within(access).getByText(FAKE_MCP_URL)).toBeInTheDocument();
    await user.click(within(access).getByRole("button", { name: "Ligar o acesso dos assistentes" }));
    expect(await within(access).findByText(/^Ligado desde \d{2}\/\d{2}\/\d{4}\.$/)).toBeInTheDocument();
    expect(await screen.findByText("O acesso está ligado; nenhum assistente entrou ainda.")).toBeInTheDocument();
    // Desligar é seguro e volta: sem confirmação, com o Desfazer ali.
    await user.click(within(access).getByRole("button", { name: "Desligar o acesso" }));
    expect(await within(access).findByText("Desligado agora.")).toBeInTheDocument();
    await user.click(within(access).getByRole("button", { name: "Desfazer" }));
    expect(await within(access).findByText(/^Ligado desde/)).toBeInTheDocument();
  });

  it("copia o endereço do servidor e anuncia ao leitor de tela", async () => {
    const { user, access } = await open();
    // Depois de abrir: o user-event troca a área de transferência quando começa.
    const writeText = useClipboard();
    await user.click(within(access).getByRole("button", { name: "Copiar endereço do servidor" }));
    expect(writeText).toHaveBeenCalledWith(FAKE_MCP_URL);
    expect(await within(access).findByText("Endereço copiado.")).toBeInTheDocument();
  });

  it("sem o MCP no servidor, mostra os passos de quem administra e nenhum botão de ligar", async () => {
    assistantsServerOff();
    const { access } = await open();
    expect(within(access).getAllByText("O acesso por assistentes está desligado neste servidor.").length).toBeGreaterThan(0);
    expect(within(access).getByText(/CF_ACCESS_MCP_AUD, MCP_PUBLIC_URL/)).toBeInTheDocument();
    expect(within(access).queryByRole("button", { name: /Ligar o acesso/ })).not.toBeInTheDocument();
    expect(screen.queryByText(FAKE_MCP_URL)).not.toBeInTheDocument();
    // Como conectar e o que pode continuam à vista (nada some).
    expect(screen.getByRole("region", { name: "Como conectar" })).toBeInTheDocument();
    expect(screen.getByRole("region", { name: "O que o assistente pode e não pode fazer" })).toBeInTheDocument();
  });

  it("lista quem entrou e bloqueia um só assistente", async () => {
    setAssistantsAccess(true);
    setAssistantClients([assistantClient(), assistantClient({ id: "unknown", name: null, answers: 0 })]);
    const { user, access } = await open();
    expect(screen.getByText(/2 assistentes já entraram \(Claude e assistente via MCP\)/)).toBeInTheDocument();
    const table = within(access).getByRole("table", { name: /^Assistentes que já entraram/ });
    expect(within(table).getByText(/Junta os assistentes que não se identificam/)).toBeInTheDocument();
    await user.click(within(table).getByRole("button", { name: "Bloquear Claude" }));
    expect(await within(table).findByRole("button", { name: "Desbloquear Claude" })).toBeInTheDocument();
    expect(within(table).getByText(/^Bloqueado em/)).toBeInTheDocument();
  });
});

describe("Assistentes de IA: como conectar", () => {
  it("uma aba com nome por cliente; o trecho traz o endereço e se copia; os da próxima etapa estão nomeados", async () => {
    const { user } = await open();
    const writeText = useClipboard();
    const connect = screen.getByRole("region", { name: "Como conectar" });
    expect(within(connect).getAllByRole("tab").map((t) => t.textContent)).toEqual([
      "Claude",
      "Claude Code",
      "ChatGPT",
      "Codex",
      "Copilot (VS Code)",
      "Gemini CLI",
      "OpenCode",
      "Outro cliente",
    ]);
    await user.click(within(connect).getByRole("tab", { name: "Codex" }));
    const panel = within(connect).getByRole("tabpanel", { name: "Codex" });
    expect(within(panel).getByText(/\[mcp_servers\.prumo\]/)).toHaveTextContent(FAKE_MCP_URL);
    await user.click(within(panel).getByRole("button", { name: "Copiar o trecho do config.toml" }));
    expect(writeText).toHaveBeenCalledWith(`[mcp_servers.prumo]\nurl = "${FAKE_MCP_URL}"`);
    expect(within(connect).getByText(/agente do Copilot no github\.com, a API Responses da OpenAI e o Gemini Enterprise/)).toBeInTheDocument();
  });
});

describe("Assistentes de IA: atividade", () => {
  it("mostra o lote do assistente com Desfazer, e a outra visão lista os acessos com a recusa em palavra", async () => {
    setAssistantsAccess(true);
    simulateMcpAnswers(FORT3, [
      { questionId: "q-s5", answer: true },
      { questionId: "q-s6", answer: false },
    ], "Claude");
    setAssistantAccesses([
      { at: new Date().toISOString(), client_name: "Claude", tool: "answer_questions", market: "b3", symbol: "FORT3", outcome: "ok", count: 2 },
      { at: new Date().toISOString(), client_name: "ChatGPT", tool: "answer_questions", market: "b3", symbol: "QBTC11", outcome: "refused_not_followed", count: null },
    ]);
    const { user } = await open();
    const activity = await screen.findByRole("region", { name: "2 respostas via MCP nos últimos 7 dias, em 1 ativo" });
    expect(within(activity).getByRole("link", { name: "FORT3" })).toBeInTheDocument();
    expect(within(activity).getByRole("button", { name: "7 dias · 2" })).toHaveAttribute("aria-pressed", "true");
    await user.click(within(activity).getByRole("button", { name: "Desfazer as 2 de FORT3" }));
    expect(await within(activity).findByText("desfeito")).toBeInTheDocument();
    expect(within(activity).getByRole("button", { name: /^Refazer as respostas de FORT3/ })).toBeInTheDocument();
    await user.click(within(activity).getByRole("button", { name: /^Todos os acessos/ }));
    const accesses = await screen.findByRole("region", { name: "2 acessos de assistentes nos últimos 7 dias" });
    await waitFor(() => expect(within(accesses).getByText("Recusado: QBTC11 não é seguido")).toBeInTheDocument());
    expect(within(accesses).getByText("Respondeu 2 perguntas de FORT3")).toBeInTheDocument();
  });
});
