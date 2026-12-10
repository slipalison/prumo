import type { AccessEntry } from "../api/assistantsTypes";
import { simulateMcpAnswers } from "../test/answersHandlers";
import { assistantClient, setAssistantAccesses, setAssistantClients, setAssistantsAccess } from "../test/assistantsHandlers";

/*
 * Os assistentes de IA na demonstração: o acesso ligado, dois assistentes que
 * já entraram e dois lotes recentes (um num seguido, outro na carteira), para
 * a Página do ativo, a aba Nota e Ajustes › Assistentes de IA mostrarem o
 * aviso do lote, a etiqueta via MCP e o Desfazer. Tudo fictício: o endereço
 * vem do banco falso (`.invalid`) e as perguntas são as do questionário falso.
 */

const HOUR = 3600 * 1000;

function ago(hours: number): string {
  return new Date(Date.now() - hours * HOUR).toISOString();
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
  ];
  setAssistantAccesses(accesses);
}
