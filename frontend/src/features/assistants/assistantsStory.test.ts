import { describe, expect, it } from "vitest";
import type { AssistantsSettings } from "../../api/assistantsTypes";
import { activityTitle, assistantsSummary, clientName, lastUseText, outcomeText, periodChip, serverOffSteps, toolText } from "./assistantsStory";
import { CLIENT_GUIDES, fillUrl } from "./clientGuides";

const URL_FICTICIA = "https://mcp.exemplo.invalid/mcp";

function settings(overrides: Partial<AssistantsSettings> = {}): AssistantsSettings {
  return {
    server: { enabled: true, url: URL_FICTICIA, missing: [] },
    access: { enabled: true, since: "2026-12-09T12:00:00Z" },
    rate_limit_per_minute: 60,
    access_log_days: 90,
    clients: [],
    ...overrides,
  };
}

const client = (id: string, name: string | null) => ({ id, name, first_seen: "2026-12-01T10:00:00Z", last_seen: "2026-12-09T10:00:00Z", answers: 1, blocked_at: null });

describe("o resumo do topo", () => {
  it("diz o estado em ordem: servidor, interruptor, quem entrou e o que respondeu", () => {
    expect(assistantsSummary(settings({ server: { enabled: false, url: null, missing: ["X"] } }), null)).toBe("O acesso por assistentes está desligado neste servidor.");
    expect(assistantsSummary(settings({ access: { enabled: false, since: null } }), null)).toBe("Nenhum assistente pode entrar agora: o acesso está desligado.");
    expect(assistantsSummary(settings(), null)).toBe("O acesso está ligado; nenhum assistente entrou ainda.");
    expect(assistantsSummary(settings({ clients: [client("oauth:a", "Claude")] }), { answers: 0, assets: 0, accesses: 2 })).toBe(
      "1 assistente já entrou (Claude); nenhuma resposta via MCP nos últimos 7 dias.",
    );
    expect(
      assistantsSummary(settings({ clients: [client("oauth:a", "Claude"), client("oauth:b", "ChatGPT"), client("unknown", null)] }), { answers: 14, assets: 3, accesses: 30 }),
    ).toBe("3 assistentes já entraram (Claude, ChatGPT e assistente via MCP); 14 respostas via MCP nos últimos 7 dias.");
  });

  it("o cliente sem nome vira “assistente via MCP”", () => {
    expect(clientName({ name: null })).toBe("assistente via MCP");
  });

  it("o último uso de hoje diz “hoje” com a hora", () => {
    // Instantes com o fuso de Brasília explícito: o texto sai no horário de
    // Brasília, qualquer que seja o fuso da máquina que roda o teste.
    const now = new Date("2026-12-09T20:00:00-03:00");
    expect(lastUseText("2026-12-09T14:32:00-03:00", now)).toBe("hoje, 14:32");
    expect(lastUseText("2026-12-08T10:05:00-03:00", now)).toBe("08/12/2026 10:05");
    // 23:30 em Brasília já é o dia seguinte em UTC, e ainda é "hoje" aqui.
    expect(lastUseText("2026-12-09T23:30:00-03:00", new Date("2026-12-09T23:45:00-03:00"))).toBe("hoje, 23:30");
  });

  it("os passos de quem administra citam as variáveis que faltam", () => {
    expect(serverOffSteps(["VAR_A", "VAR_B"])[1]).toContain("(VAR_A, VAR_B)");
    expect(serverOffSteps([])[1]).not.toContain("(");
  });
});

describe("a atividade", () => {
  const count = { answers: 14, assets: 3, accesses: 52 };

  it("o título conclui pela visão escolhida, e o vazio diz o período", () => {
    expect(activityTitle(count, "7d", "answers")).toBe("14 respostas via MCP nos últimos 7 dias, em 3 ativos");
    expect(activityTitle(count, "30d", "access")).toBe("52 acessos de assistentes nos últimos 30 dias");
    expect(activityTitle({ answers: 0, assets: 0, accesses: 0 }, "all", "answers")).toBe("Nenhuma resposta via MCP desde o começo");
    expect(activityTitle({ answers: 1, assets: 1, accesses: 1 }, "7d", "access")).toBe("1 acesso de assistentes nos últimos 7 dias");
  });

  it("o chip do período leva a conta da visão", () => {
    expect(periodChip("7d", count, "answers")).toBe("7 dias · 14");
    expect(periodChip("all", count, "access")).toBe("Tudo · 52");
  });

  it("a ferramenta vira frase, e uma desconhecida aparece pelo nome", () => {
    expect(toolText({ tool: "answer_questions", symbol: "FORT3", count: 3 })).toBe("Respondeu 3 perguntas de FORT3");
    expect(toolText({ tool: "answer_questions", symbol: "FORT3", count: 1 })).toBe("Respondeu 1 pergunta de FORT3");
    expect(toolText({ tool: "list_followed_assets", symbol: null, count: null })).toBe("Listou os seus ativos");
    expect(toolText({ tool: "get_asset_profile", symbol: "FORT3", count: null })).toBe("Leu a ficha de FORT3");
    expect(toolText({ tool: "undo_last_batch", symbol: "FORT3", count: 2 })).toBe("Desfez 2 respostas de FORT3");
    expect(toolText({ tool: "get_questionnaire", symbol: "FAKE11", count: null })).toBe("Leu o questionário de FAKE11");
    expect(toolText({ tool: "nova_ferramenta", symbol: null, count: null })).toBe("Usou nova_ferramenta");
  });

  it("a recusa diz o motivo em palavra", () => {
    expect(outcomeText({ outcome: "ok", symbol: null })).toBe("Feito");
    expect(outcomeText({ outcome: "refused_not_followed", symbol: "FORT3" })).toBe("Recusado: FORT3 não é seguido");
    expect(outcomeText({ outcome: "refused_disabled", symbol: null })).toBe("Recusado: acesso desligado");
  });
});

describe("como conectar", () => {
  it("cada cliente tem nome e passos; o trecho recebe o endereço do servidor e nunca traz um endereço escrito", () => {
    expect(CLIENT_GUIDES.map((g) => g.label)).toEqual(["Claude", "Claude Code", "ChatGPT", "Codex", "Copilot (VS Code)", "Gemini CLI", "OpenCode", "Outro cliente"]);
    for (const guide of CLIENT_GUIDES) {
      expect(guide.steps.length).toBeGreaterThan(1);
      if (guide.snippet) {
        expect(guide.snippet.code).toContain("{url}");
        expect(fillUrl(guide.snippet.code, URL_FICTICIA)).toContain(URL_FICTICIA);
        expect(guide.snippet.code).not.toMatch(/https:\/\/[^"]*prumo/);
      }
    }
    expect(fillUrl("url = {url}", null)).toBe("url = <endereço do servidor>");
  });
});
