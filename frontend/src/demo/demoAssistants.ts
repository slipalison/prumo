import type { AccessEntry, AssistantChange } from "../api/assistantsTypes";
import { simulateMcpAnswers } from "../test/answersHandlers";
import {
  assistantChange,
  assistantClient,
  changeId,
  setAssistantAccesses,
  setAssistantChanges,
  setAssistantClients,
  setAssistantsAccess,
} from "../test/assistantsHandlers";
import { followSymbols, holdSymbols, setFakeCeiling } from "../test/marketHandlers";
import { FIRST_PORTFOLIO_ID } from "../test/scope";

/*
 * Os assistentes de IA na demonstração: o acesso ligado, dois assistentes que
 * já entraram e dois lotes recentes (um num seguido, outro na carteira), para
 * a Página do ativo, a aba Nota e Ajustes › Assistentes de IA mostrarem o
 * aviso do lote, a etiqueta via MCP e o Desfazer. Tudo fictício: o endereço
 * vem do banco falso (`.invalid`) e as perguntas são as do questionário falso.
 *
 * As mudanças do MCP 2 (mcp2 § 5): onze, em todos os estados (aberta, desfeita
 * pela pessoa, desfeita pelo assistente, com lançamento, no limite e superada),
 * na B3 e nos EUA, na carteira "Aposentadoria" (a carteira 1 da demonstração).
 * Limitação: TIJO11 e DELT3 mostram o bloqueio que a mudança traz, mas a
 * demonstração não cria o lançamento de TIJO11 nem enche os seguidos até o
 * limite (encher mudaria as outras telas). O estado de ponta a ponta fica nos
 * testes.
 */

const HOUR = 3600 * 1000;

function ago(hours: number): string {
  return new Date(Date.now() - hours * HOUR).toISOString();
}

const RETIREMENT = { id: FIRST_PORTFOLIO_ID, name: "Aposentadoria" };

/**
 * As mudanças da demonstração, da mais nova para a mais velha. `at` dá a hora
 * de "h horas atrás" (`hoursAgo`; o teste passa um agora fixo).
 */
export function demoChanges(hoursAgo: (hours: number) => string = ago): AssistantChange[] {
  const claude = { client_name: "Claude" };
  const chatgpt = { client_name: "ChatGPT" };
  return [
    assistantChange({
      ...claude,
      id: changeId(1),
      at: hoursAgo(1),
      action: "add_asset",
      symbol: "FORT3",
      asset_class: "br_stocks",
      portfolio: RETIREMENT,
      after: { quantity: "100", average_price: "38.50", ceiling: { method: "bazin", value: null } },
    }),
    assistantChange({ ...claude, id: changeId(2), at: hoursAgo(1.2), action: "follow", symbol: "FORT3", asset_class: "br_stocks" }),
    assistantChange({
      ...claude,
      id: changeId(3),
      at: hoursAgo(3),
      action: "set_ceiling",
      symbol: "FAKE11",
      asset_class: "br_reits",
      portfolio: RETIREMENT,
      before: { method: "manual", value: 92 },
      after: { method: "fund_yield", value: null },
    }),
    assistantChange({ ...chatgpt, id: changeId(4), at: hoursAgo(5), action: "follow", market: "us", symbol: "XREIT", asset_class: "us_reits" }),
    assistantChange({ ...chatgpt, id: changeId(5), at: hoursAgo(26), action: "follow", symbol: "HOLD4", asset_class: "br_stocks" }),
    assistantChange({ ...chatgpt, id: changeId(6), at: hoursAgo(27), action: "unfollow", symbol: "BETA3", asset_class: "br_stocks" }),
    assistantChange({
      ...claude,
      id: changeId(7),
      at: hoursAgo(48),
      action: "unfollow",
      market: "us",
      symbol: "XETF",
      asset_class: "intl_stocks",
      undone: { at: hoursAgo(47.5), origin: "app" },
      can_undo: false,
    }),
    assistantChange({ ...claude, id: changeId(8), at: hoursAgo(72), action: "follow", symbol: "NOVA3", undone: { at: hoursAgo(71.9), origin: "mcp" }, can_undo: false }),
    assistantChange({
      ...claude,
      id: changeId(9),
      at: hoursAgo(96),
      action: "add_asset",
      symbol: "TIJO11",
      asset_class: "br_reits",
      portfolio: RETIREMENT,
      after: { quantity: "8", average_price: "58.00", ceiling: null },
      can_undo: false,
      blocked: "has_records",
    }),
    assistantChange({ ...claude, id: changeId(10), at: hoursAgo(120), action: "unfollow", symbol: "DELT3", can_undo: false, blocked: "limit" }),
    assistantChange({
      ...claude,
      id: changeId(11),
      at: hoursAgo(144),
      action: "set_ceiling",
      symbol: "FAKE11",
      asset_class: "br_reits",
      portfolio: RETIREMENT,
      before: { method: "nav", value: null },
      after: { method: "manual", value: 92 },
      can_undo: false,
      blocked: "changed_later",
    }),
  ];
}

/** O mundo da demonstração coerente com as mudanças abertas: o que o assistente fez está feito. */
function applyDemoChanges(): void {
  holdSymbols(["FORT3", "TIJO11"]);
  followSymbols(["FORT3", "HOLD4"]);
  setFakeCeiling("FORT3", { method: "bazin", value: null });
  setFakeCeiling("FAKE11", { method: "fund_yield", value: null });
  setAssistantChanges(demoChanges());
}

export function seedDemoAssistants(): void {
  setAssistantsAccess(true, ago(24 * 6));
  setAssistantClients([
    assistantClient({ id: "oauth:claude-demo", name: "Claude", first_seen: ago(24 * 6), last_seen: ago(2), answers: 3 }),
    assistantClient({ id: "oauth:chatgpt-demo", name: "ChatGPT", first_seen: ago(24 * 3), last_seen: ago(26), answers: 2 }),
  ]);
  // Um seguido: o Claude respondeu três perguntas de ALFA4 há duas horas.
  simulateMcpAnswers(
    { market: "b3", symbol: "ALFA4", assetClass: "br_stocks", followed: true, held: false, assetId: null },
    [
      { questionId: "q-s5", answer: true },
      { questionId: "q-s6", answer: false },
      { questionId: "q-s7", answer: true },
    ],
    "Claude",
    ago(2),
    "Pela leitura do último relatório anual (exemplo fictício).",
  );
  // Na carteira: o ChatGPT mudou duas respostas de KNRI11 ontem (muda a nota do aporte).
  simulateMcpAnswers(
    { market: "b3", symbol: "KNRI11", assetClass: "br_reits", followed: false, held: true, assetId: "a-knri" },
    [
      { questionId: "r3", answer: false },
      { questionId: "r4", answer: false },
    ],
    "ChatGPT",
    ago(26),
  );
  const accesses: AccessEntry[] = [
    { at: ago(2), client_name: "Claude", tool: "answer_questions", market: "b3", symbol: "ALFA4", outcome: "ok", count: 3 },
    { at: ago(2.1), client_name: "Claude", tool: "get_questionnaire", market: "b3", symbol: "ALFA4", outcome: "ok", count: null },
    { at: ago(2.2), client_name: "Claude", tool: "list_followed_assets", market: null, symbol: null, outcome: "ok", count: null },
    { at: ago(5), client_name: "Claude", tool: "answer_questions", market: "b3", symbol: "QBTC11", outcome: "refused_not_followed", count: null },
    { at: ago(26), client_name: "ChatGPT", tool: "answer_questions", market: "b3", symbol: "KNRI11", outcome: "ok", count: 2 },
    { at: ago(26.1), client_name: "ChatGPT", tool: "get_questionnaire", market: "b3", symbol: "KNRI11", outcome: "ok", count: null },
    // MCP 2: carteira, busca, Rastreador, seguir, adicionar e teto, com duas recusas.
    { at: ago(0.9), client_name: "Claude", tool: "get_portfolio", market: null, symbol: null, outcome: "ok", count: null },
    { at: ago(1), client_name: "Claude", tool: "add_to_portfolio", market: "b3", symbol: "FORT3", outcome: "ok", count: null },
    { at: ago(1.05), client_name: "Claude", tool: "add_to_portfolio", market: "b3", symbol: "FORT3", outcome: "refused_ambiguous", count: null },
    { at: ago(1.2), client_name: "Claude", tool: "follow_asset", market: "b3", symbol: "FORT3", outcome: "ok", count: null },
    { at: ago(1.3), client_name: "Claude", tool: "search_assets", market: null, symbol: null, outcome: "ok", count: null },
    { at: ago(3), client_name: "Claude", tool: "set_ceiling", market: "b3", symbol: "FAKE11", outcome: "ok", count: null },
    { at: ago(3.1), client_name: "Claude", tool: "set_ceiling", market: "us", symbol: "XMPL", outcome: "refused_not_held", count: null },
    { at: ago(4), client_name: "ChatGPT", tool: "screen_assets", market: null, symbol: null, outcome: "ok", count: null },
    { at: ago(5), client_name: "ChatGPT", tool: "follow_asset", market: "us", symbol: "XREIT", outcome: "ok", count: null },
    { at: ago(6), client_name: "ChatGPT", tool: "get_income", market: null, symbol: null, outcome: "ok", count: null },
    { at: ago(6.1), client_name: "ChatGPT", tool: "get_taxes", market: null, symbol: null, outcome: "ok", count: null },
    { at: ago(6.2), client_name: "ChatGPT", tool: "list_contributions", market: null, symbol: null, outcome: "ok", count: null },
    { at: ago(71.9), client_name: "Claude", tool: "undo_last_batch", market: "b3", symbol: "NOVA3", outcome: "ok", count: null },
  ];
  setAssistantAccesses(accesses.toSorted((a, b) => Date.parse(b.at) - Date.parse(a.at)));
  applyDemoChanges();
}
