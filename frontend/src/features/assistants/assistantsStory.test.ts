import { describe, expect, it } from "vitest";
import type { AssistantsSettings } from "../../api/assistantsTypes";
import { offending } from "../../test/bannedWords";
import {
  ACCESS_SCOPE_OFF,
  ACCESS_SCOPE_ON,
  ACTIVITY_CAP,
  activityCut,
  activityTitle,
  assistantsSummary,
  CAN_CHANGE,
  CAN_CHANGE_LEAD,
  CAN_READ,
  canFooter,
  CANNOT,
  clientName,
  EMPTY_ACCESS,
  EMPTY_ANSWERS,
  EMPTY_CHANGES,
  lastUseText,
  outcomeText,
  periodChip,
  retentionText,
  serverOffSteps,
  toolText,
  unfilteredRows,
  viewOption,
} from "./assistantsStory";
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
    expect(assistantsSummary(settings({ clients: [client("oauth:a", "Claude")] }), { answers: 0, assets: 0, accesses: 2, changes: 0, batches: 0 })).toBe(
      "1 assistente já entrou (Claude); nenhuma resposta nem mudança via MCP nos últimos 7 dias.",
    );
    expect(
      assistantsSummary(settings({ clients: [client("oauth:a", "Claude"), client("oauth:b", "ChatGPT"), client("unknown", null)] }), {
        answers: 14,
        assets: 3,
        accesses: 30,
        changes: 0,
        batches: 0,
      }),
    ).toBe("3 assistentes já entraram (Claude, ChatGPT e assistente via MCP); 14 respostas via MCP nos últimos 7 dias.");
  });

  it("conta respostas e mudanças dos últimos 7 dias, só as partes que existem, no singular e no plural", () => {
    const two = settings({ clients: [client("oauth:a", "Claude"), client("oauth:b", "ChatGPT")] });
    const week = (answers: number, changes: number) => ({ answers, assets: 1, accesses: 9, changes, batches: 0 });
    const head = "2 assistentes já entraram (Claude e ChatGPT); ";
    expect(assistantsSummary(two, week(0, 0))).toBe(`${head}nenhuma resposta nem mudança via MCP nos últimos 7 dias.`);
    expect(assistantsSummary(two, week(5, 0))).toBe(`${head}5 respostas via MCP nos últimos 7 dias.`);
    expect(assistantsSummary(two, week(1, 0))).toBe(`${head}1 resposta via MCP nos últimos 7 dias.`);
    expect(assistantsSummary(two, week(0, 3))).toBe(`${head}3 mudanças via MCP nos últimos 7 dias.`);
    expect(assistantsSummary(two, week(0, 1))).toBe(`${head}1 mudança via MCP nos últimos 7 dias.`);
    expect(assistantsSummary(two, week(5, 3))).toBe(`${head}5 respostas e 3 mudanças via MCP nos últimos 7 dias.`);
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
  const count = { answers: 14, assets: 3, accesses: 52, changes: 11, batches: 0 };

  it("o título conclui pela visão escolhida, e o vazio diz o período", () => {
    expect(activityTitle(count, "7d", "answers")).toBe("14 respostas via MCP nos últimos 7 dias, em 3 ativos");
    expect(activityTitle(count, "30d", "access")).toBe("52 acessos de assistentes nos últimos 30 dias");
    expect(activityTitle({ answers: 0, assets: 0, accesses: 0, changes: 0, batches: 0 }, "all", "answers")).toBe("Nenhuma resposta via MCP desde o começo");
    expect(activityTitle({ answers: 1, assets: 1, accesses: 1, changes: 1, batches: 0 }, "7d", "access")).toBe("1 acesso de assistentes nos últimos 7 dias");
  });

  it("a visão Mudanças: título por período, no singular e no plural", () => {
    const none = { answers: 3, assets: 1, accesses: 5, changes: 0, batches: 0 };
    expect(activityTitle(none, "7d", "changes")).toBe("Nenhuma mudança via MCP nos últimos 7 dias");
    expect(activityTitle(none, "30d", "changes")).toBe("Nenhuma mudança via MCP nos últimos 30 dias");
    expect(activityTitle(none, "all", "changes")).toBe("Nenhuma mudança via MCP desde o começo");
    expect(activityTitle({ ...none, changes: 1 }, "7d", "changes")).toBe("1 mudança via MCP nos últimos 7 dias");
    expect(activityTitle(count, "7d", "changes")).toBe("11 mudanças via MCP nos últimos 7 dias");
  });

  it("o chip do período leva a conta da visão; sem o dado, só o período", () => {
    expect(periodChip("7d", count, "answers")).toBe("7 dias · 14");
    expect(periodChip("all", count, "access")).toBe("Tudo · 52");
    expect(periodChip("30d", count, "changes")).toBe("30 dias · 11");
    expect(periodChip("7d", null, "changes")).toBe("7 dias");
  });

  it("a opção do seletor leva a conta; sem o dado, só o nome", () => {
    expect(viewOption("changes", 3)).toBe("Mudanças · 3");
    expect(viewOption("answers", 0)).toBe("Respostas · 0");
    expect(viewOption("access", null)).toBe("Todos os acessos");
  });

  it("o vazio de cada visão diz o que vem, e a guarda vale para respostas e mudanças", () => {
    expect(EMPTY_ANSWERS).toContain("o lote aparece aqui");
    expect(EMPTY_CHANGES).toContain("a mudança aparece aqui, com Desfazer");
    expect(EMPTY_ACCESS).toContain("aceito ou recusado");
    expect(retentionText(90)).toBe("Os acessos ficam guardados por 90 dias; as respostas e as mudanças, para sempre.");
  });

  it("a ferramenta vira frase, e uma desconhecida aparece pelo nome", () => {
    const ok = (tool: string, symbol: string | null = null, count: number | null = null, market: "b3" | "us" | null = null) =>
      toolText({ tool, symbol, count, market, outcome: "ok" });
    expect(ok("answer_questions", "FORT3", 3)).toBe("Respondeu 3 perguntas de FORT3");
    expect(ok("answer_questions", "FORT3", 1)).toBe("Respondeu 1 pergunta de FORT3");
    expect(ok("list_followed_assets")).toBe("Listou os seus ativos");
    expect(ok("get_asset_profile", "FORT3")).toBe("Leu a ficha de FORT3");
    expect(ok("undo_last_batch", "FORT3", 2)).toBe("Desfez 2 respostas de FORT3");
    expect(ok("get_seal", "FORT3")).toBe("Leu o Selo Prumo de FORT3");
    expect(ok("get_asset_movement", "FORT3")).toBe("Leu o movimento do preço de FORT3");
    expect(ok("get_questionnaire", "FAKE11")).toBe("Leu o questionário de FAKE11");
    expect(ok("nova_ferramenta")).toBe("Usou nova_ferramenta");
  });

  it("as leituras do cálculo, do histórico e das áreas que chegaram depois viram frase", () => {
    const phrases: [string, string, string][] = [
      ["plan_contribution", "Calculou um aporte", "Pediu para calcular um aporte"],
      ["compare_paths", "Comparou os caminhos do aporte", "Pediu para comparar os caminhos do aporte"],
      ["get_price_history", "Leu o histórico de preços", "Pediu para ler o histórico de preços"],
      ["simulate", "Simulou um aporte no passado", "Pediu para simular um aporte no passado"],
      ["get_performance", "Leu a rentabilidade", "Pediu para ler a rentabilidade"],
      ["get_risk", "Leu o risco da carteira", "Pediu para ler o risco da carteira"],
      ["get_analysis", "Leu os pontos a ver", "Pediu para ler os pontos a ver"],
      ["get_income_history", "Leu o histórico da renda", "Pediu para ler o histórico da renda"],
      ["get_income_projection", "Leu a projeção da renda", "Pediu para ler a projeção da renda"],
      ["get_agenda", "Leu a agenda", "Pediu para ler a agenda"],
      ["get_news", "Leu as notícias", "Pediu para ler as notícias"],
      ["get_objectives", "Leu os objetivos", "Pediu para ler os objetivos"],
      ["get_objective_strategies", "Leu as estratégias de um objetivo", "Pediu para ler as estratégias de um objetivo"],
      ["get_basket_candidates", "Leu a cesta", "Pediu para ler a cesta"],
      ["calculate", "Usou uma calculadora", "Pediu para usar uma calculadora"],
      ["get_composition", "Leu a composição da carteira", "Pediu para ler a composição da carteira"],
      ["get_results", "Leu os resultados trimestrais", "Pediu para ler os resultados trimestrais"],
      ["compare_assets", "Comparou ativos", "Pediu para comparar ativos"],
      ["get_tax_return", "Leu a declaração anual", "Pediu para ler a declaração anual"],
      ["get_seal", "Leu o Selo Prumo", "Pediu para ler o Selo Prumo"],
      ["get_movements", "Leu os movimentos do pregão", "Pediu para ler os movimentos do pregão"],
      ["get_asset_movement", "Leu o movimento do preço", "Pediu para ler o movimento do preço"],
    ];
    for (const [tool, done, asked] of phrases) {
      expect(toolText({ tool, symbol: null, count: null, market: null, outcome: "ok" })).toBe(done);
      expect(toolText({ tool, symbol: null, count: null, market: null, outcome: "refused_invalid" })).toBe(asked);
    }
  });

  it("as ferramentas do MCP 2: o aceito no passado, o recusado como pedido", () => {
    const entry = (tool: string, outcome: string, symbol: string | null = null, market: "b3" | "us" | null = null, count: number | null = null) =>
      toolText({ tool, symbol, count, market, outcome });
    expect(entry("get_portfolio", "ok")).toBe("Leu a carteira");
    expect(entry("get_portfolio", "refused_disabled")).toBe("Pediu para ler a carteira");
    expect(entry("list_contributions", "ok")).toBe("Leu os aportes");
    expect(entry("list_contributions", "failed")).toBe("Pediu para ler os aportes");
    expect(entry("get_income", "ok")).toBe("Leu os proventos recebidos");
    expect(entry("get_income", "ok", "FAKE11", "b3")).toBe("Leu os proventos de FAKE11");
    expect(entry("get_income", "refused_blocked")).toBe("Pediu para ler os proventos");
    expect(entry("get_taxes", "ok")).toBe("Leu os impostos");
    expect(entry("get_taxes", "refused_invalid")).toBe("Pediu para ler os impostos");
    expect(entry("search_assets", "ok")).toBe("Buscou ativos");
    expect(entry("search_assets", "refused_disabled")).toBe("Pediu para buscar ativos");
    expect(entry("screen_assets", "ok")).toBe("Usou o Rastreador");
    expect(entry("screen_assets", "refused_invalid")).toBe("Pediu para usar o Rastreador");
    expect(entry("follow_asset", "ok", "FORT3", "b3")).toBe("Seguiu FORT3");
    expect(entry("follow_asset", "ok", "XREIT", "us")).toBe("Pôs XREIT na lista de estudo");
    expect(entry("follow_asset", "refused_limit", "FORT3", "b3")).toBe("Pediu para seguir FORT3");
    expect(entry("follow_asset", "refused_limit", "XREIT", "us")).toBe("Pediu para pôr XREIT na lista de estudo");
    expect(entry("unfollow_asset", "ok", "BETA3", "b3")).toBe("Deixou de seguir BETA3");
    expect(entry("unfollow_asset", "ok", "XETF", "us")).toBe("Tirou XETF da lista de estudo");
    expect(entry("unfollow_asset", "refused_not_found", "BETA3", "b3")).toBe("Pediu para deixar de seguir BETA3");
    expect(entry("unfollow_asset", "refused_not_found", "XETF", "us")).toBe("Pediu para tirar XETF da lista de estudo");
    expect(entry("add_to_portfolio", "ok", "FORT3", "b3")).toBe("Adicionou FORT3 a uma carteira");
    expect(entry("add_to_portfolio", "refused_ambiguous", "FORT3", "b3")).toBe("Pediu para adicionar FORT3 a uma carteira");
    expect(entry("set_ceiling", "ok", "FAKE11", "b3")).toBe("Mudou o teto de FAKE11");
    expect(entry("set_ceiling", "refused_not_held", "XMPL", "us")).toBe("Pediu para mudar o teto de XMPL");
    expect(entry("answer_questions", "refused_not_followed", "QBTC11", "b3")).toBe("Pediu para responder perguntas de QBTC11");
    expect(entry("get_cash", "ok")).toBe("Leu o caixa");
    expect(entry("create_portfolio", "ok")).toBe("Criou uma carteira");
    expect(entry("create_portfolio", "refused_duplicate")).toBe("Pediu para criar uma carteira");
    expect(entry("update_portfolio", "ok")).toBe("Editou uma carteira");
    expect(entry("set_class_targets", "refused_invalid")).toBe("Pediu para mudar as metas por classe");
    expect(entry("list_transactions", "ok")).toBe("Leu os lançamentos");
    expect(entry("add_transaction", "ok", "FORT3", "b3")).toBe("Lançou em FORT3");
    expect(entry("add_transaction", "refused_not_held", "QBTC11", "b3")).toBe("Pediu para lançar em QBTC11");
    expect(entry("update_transaction", "ok", "FORT3", "b3")).toBe("Editou um lançamento de FORT3");
    expect(entry("delete_transaction", "refused_not_found")).toBe("Pediu para apagar um lançamento");
    expect(entry("register_contribution", "ok")).toBe("Registrou um aporte");
    expect(entry("transfer_position", "ok", "FORT3", "b3")).toBe("Transferiu FORT3 entre carteiras");
    expect(entry("preview_b3_import", "ok", null, "b3")).toBe("Fez a prévia da importação da B3");
    expect(entry("commit_b3_import", "ok", null, "b3", 12)).toBe("Importou da B3: 12 lançamentos e proventos");
    expect(entry("commit_b3_import", "ok", null, "b3", 1)).toBe("Importou da B3: 1 lançamento ou provento");
    expect(entry("commit_b3_import", "ok", null, "b3", 0)).toBe("Importou da B3");
    expect(entry("commit_b3_import", "refused_invalid", null, "b3")).toBe("Pediu para importar da B3");
    expect(entry("undo_last_batch", "ok", "FORT3", "b3", 3)).toBe("Desfez 3 respostas de FORT3");
    expect(entry("undo_last_batch", "ok", "NOVA3", "b3", null)).toBe("Desfez uma mudança de NOVA3");
    expect(entry("undo_last_batch", "ok")).toBe("Desfez uma mudança");
    expect(entry("undo_last_batch", "ok", "NOVA3", "b3", 0)).toBe("Tentou desfazer uma mudança de NOVA3: nada se desfez");
    expect(entry("undo_last_batch", "ok", null, null, 0)).toBe("Tentou desfazer uma mudança: nada se desfez");
    expect(entry("undo_last_batch", "refused_rate_limit")).toBe("Pediu para desfazer uma mudança");
    expect(entry("ferramenta_nova", "refused_invalid", "FORT3")).toBe("Pediu ferramenta_nova de FORT3");
    // Um nome que coincide com propriedade de objeto não vira função.
    expect(entry("constructor", "ok")).toBe("Usou constructor");
  });

  it("as escritas do PR 2: o aceito no passado, o recusado como pedido", () => {
    const entry = (tool: string, outcome: string, symbol: string | null = null, count: number | null = null) =>
      toolText({ tool, symbol, count, market: symbol ? "b3" : null, outcome });
    const phrases: [string, string, string][] = [
      ["manage_objective", "Mexeu nos objetivos", "Pediu para mexer nos objetivos"],
      ["set_objective_strategy", "Mudou a estratégia de um objetivo", "Pediu para mudar a estratégia de um objetivo"],
      ["manage_income", "Mexeu nos proventos", "Pediu para mexer nos proventos"],
      ["update_taxes", "Mudou dados do imposto", "Pediu para mudar dados do imposto"],
      ["manage_taxpayer", "Mexeu num titular do IR", "Pediu para mexer num titular do IR"],
      ["set_asset_limit", "Mudou o limite por ativo", "Pediu para mudar o limite por ativo"],
      ["set_analysis_rules", "Mudou as regras da análise", "Pediu para mudar as regras da análise"],
      ["set_income_auto", "Mudou os proventos automáticos", "Pediu para mudar os proventos automáticos"],
      ["set_alerts", "Mudou os alertas", "Pediu para mudar os alertas"],
      ["set_basket_settings", "Mudou os ajustes da cesta", "Pediu para mudar os ajustes da cesta"],
      ["set_seal", "Mudou o Selo Prumo", "Pediu para mudar o Selo Prumo"],
      ["manage_saved_screen", "Mexeu nos filtros guardados", "Pediu para mexer nos filtros guardados"],
      ["manage_checklist", "Mexeu nas perguntas do questionário", "Pediu para mexer nas perguntas do questionário"],
      ["adopt_auto_answers", "Passou 0 respostas ao dado", "Pediu para usar o dado no lugar das respostas"],
    ];
    for (const [tool, done, asked] of phrases) {
      expect(entry(tool, "ok")).toBe(done);
      expect(entry(tool, "refused_invalid")).toBe(asked);
    }
    expect(entry("manage_income", "ok", "FAKE11")).toBe("Mexeu nos proventos de FAKE11");
    expect(entry("adopt_auto_answers", "ok", null, 1)).toBe("Passou 1 resposta ao dado");
    expect(entry("adopt_auto_answers", "ok", null, 4)).toBe("Passou 4 respostas ao dado");
  });

  it("a recusa diz o motivo em palavra; código novo aparece pelo nome, nunca como undefined", () => {
    const of = (outcome: string, symbol: string | null = null, market: "b3" | "us" | null = null) => outcomeText({ outcome, symbol, market });
    expect(of("ok")).toBe("Feito");
    expect(of("refused_not_followed", "FORT3")).toBe("Recusado: FORT3 não é seguido");
    expect(of("refused_disabled")).toBe("Recusado: acesso desligado");
    expect(of("refused_rate_limit")).toBe("Recusado: limite de gravações por minuto");
    expect(of("refused_not_held", "XMPL")).toBe("Recusado: XMPL não está na carteira");
    expect(of("refused_not_held")).toBe("Recusado: ativo fora da carteira");
    expect(of("refused_ambiguous", "FORT3")).toBe("Recusado: faltou dizer qual carteira");
    expect(of("refused_not_found", "ZZZZ3")).toBe("Recusado: ZZZZ3 não encontrado");
    expect(of("refused_not_found")).toBe("Recusado: não encontrado");
    expect(of("refused_duplicate")).toBe("Recusado: já existe");
    expect(of("refused_duplicate", "FORT3")).toBe("Recusado: FORT3 já está nessa carteira");
    expect(of("refused_limit", null, "us")).toBe("Recusado: lista de estudo cheia");
    expect(of("refused_limit", null, "b3")).toBe("Recusado: seguidos no limite");
    expect(of("refused_out_of_scope")).toBe("Recusado: esse ativo entra só pelo app");
    expect(of("refused_qualquer")).toBe("Recusado (código refused_qualquer)");
    expect(of("estranho")).toBe("Resultado: estranho");
    expect(of("toString")).toBe("Resultado: toString");
  });
});

describe("o que o assistente pode e não pode fazer", () => {
  it("o que ligar abre fala da carteira com valores, das mudanças e de para onde vai o que ele lê", () => {
    for (const word of ["carteira com valores", "preço médio", "aportes", "proventos recebidos", "impostos", "empresa que oferece o assistente"]) {
      expect(ACCESS_SCOPE_OFF).toContain(word);
    }
    expect(ACCESS_SCOPE_ON).toContain("Atividade › Mudanças");
  });

  it("três listas, com o que não pode por extenso e nenhum “nunca vê”", () => {
    expect(CAN_READ).toHaveLength(5);
    expect(CAN_CHANGE).toHaveLength(16);
    expect(CAN_CHANGE).toContain("Importar o extrato da Área do Investidor da B3, depois de mostrar a prévia.");
    expect(CAN_CHANGE).toContain("Lançar, editar e apagar proventos lançados à mão.");
    expect(CANNOT).toContain("Apagar uma carteira.");
    expect(CANNOT).toContain("Apagar provento automático ou importado.");
    expect(CANNOT).toContain("Vincular ou desvincular o Telegram, ou mandar o teste.");
    expect(CANNOT).toContain("Ver ou informar CPF, documentos, e-mail ou número de conta da corretora.");
    // Apagar pergunta respondida pode (o Desfazer devolve as respostas); restaurar o padrão, não.
    expect(CANNOT).toContain("Restaurar o padrão do questionário.");
    expect(CANNOT.join(" ")).not.toMatch(/proventos, e importar|Adicionar renda fixa|dados de impostos|perguntas do questionário/);
    const all = [...CAN_READ, CAN_CHANGE_LEAD, ...CAN_CHANGE, ...CANNOT, ACCESS_SCOPE_OFF, ACCESS_SCOPE_ON, canFooter(60)];
    for (const line of all) expect(line).not.toContain("nunca vê");
    expect(offending(all)).toEqual([]);
  });

  it("o rodapé traz o limite do servidor, somando respostas e mudanças", () => {
    expect(canFooter(60)).toContain("60 gravações por minuto");
    expect(canFooter(60)).toContain("respostas e mudanças");
    expect(canFooter(30)).toContain("30 gravações por minuto");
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

describe("o recorte de cada visão da atividade, pela ordem", () => {
  it("no teto, diz quais entraram; abaixo, quantas e em que ordem", () => {
    expect(activityCut("answers", { by: "at", dir: "desc" }, 100)).toBe("Os 100 lotes mais recentes do período");
    expect(activityCut("answers", { by: "at", dir: "asc" }, 100)).toBe("Os 100 lotes mais antigos do período");
    expect(activityCut("answers", { by: "at", dir: "desc" }, 12)).toBe("12 lotes, do mais novo para o mais velho");
    expect(activityCut("answers", { by: "at", dir: "asc" }, 12)).toBe("12 lotes, do mais velho para o mais novo");
    expect(activityCut("answers", { by: "count", dir: "desc" }, 100)).toBe("Os 100 maiores lotes do período");
    expect(activityCut("answers", { by: "count", dir: "asc" }, 100)).toBe("Os 100 menores lotes do período");
    expect(activityCut("answers", { by: "count", dir: "desc" }, 3)).toBe("3 lotes, do maior para o menor");
    expect(activityCut("answers", { by: "client", dir: "asc" }, 100)).toBe("Os 100 primeiros pelo assistente, de A a Z");
    expect(activityCut("answers", { by: "symbol", dir: "desc" }, 4)).toBe("4 lotes, pelo ativo, de Z a A");
  });

  it("mudanças no feminino, com o tipo de mudança", () => {
    expect(activityCut("changes", { by: "at", dir: "desc" }, 100)).toBe("As 100 mudanças mais recentes do período");
    expect(activityCut("changes", { by: "at", dir: "asc" }, 100)).toBe("As 100 mudanças mais antigas do período");
    expect(activityCut("changes", { by: "at", dir: "desc" }, 7)).toBe("7 mudanças, da mais nova para a mais velha");
    expect(activityCut("changes", { by: "action", dir: "asc" }, 100)).toBe("As 100 primeiras pelo tipo de mudança");
    expect(activityCut("changes", { by: "action", dir: "desc" }, 7)).toBe("7 mudanças, pelo tipo de mudança, ao contrário");
    expect(activityCut("changes", { by: "client", dir: "asc" }, 100)).toBe("As 100 primeiras pelo assistente, de A a Z");
  });

  it("acessos com teto de 200, e as recusas e falhas antes ou por último", () => {
    expect(ACTIVITY_CAP).toEqual({ answers: 100, changes: 100, access: 200 });
    expect(activityCut("access", { by: "at", dir: "desc" }, 200)).toBe("Os 200 acessos mais recentes do período");
    expect(activityCut("access", { by: "outcome", dir: "asc" }, 200)).toBe("Os 200 primeiros, recusas e falhas antes");
    expect(activityCut("access", { by: "outcome", dir: "desc" }, 200)).toBe("Os 200 primeiros, recusas e falhas por último");
    expect(activityCut("access", { by: "outcome", dir: "asc" }, 9)).toBe("9 acessos, recusas e falhas primeiro");
    expect(activityCut("access", { by: "symbol", dir: "asc" }, 9)).toBe("9 acessos, pelo ativo, de A a Z");
  });

  it("com menos de duas linhas não há ordem a dizer, e nada recomenda", () => {
    expect(activityCut("access", { by: "at", dir: "desc" }, 1)).toBeNull();
    expect(activityCut("access", { by: "at", dir: "desc" }, 0)).toBeNull();
    const all = (["answers", "changes", "access"] as const).flatMap((view) =>
      ["at", "client", "symbol", "count", "action", "outcome"].flatMap((by) =>
        (["asc", "desc"] as const).flatMap((dir) => [activityCut(view, { by, dir }, 5), activityCut(view, { by, dir }, 200)]),
      ),
    );
    expect(offending(all.filter((text): text is string => text !== null))).toEqual([]);
  });
});

describe("quantas linhas a visão tem sem o filtro do período (o Ordenar por conta essa)", () => {
  const all = { answers: 5, assets: 1, accesses: 2, changes: 3, batches: 4 };

  it("cada visão conta as próprias linhas em todo o período, sem o teto da lista", () => {
    expect(unfilteredRows(all, "access")).toBe(2);
    expect(unfilteredRows(all, "changes")).toBe(3);
    // Respostas: a lista é de lotes; cinco respostas em quatro lotes são quatro linhas.
    expect(unfilteredRows(all, "answers")).toBe(4);
  });
});
