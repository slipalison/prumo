import { describe, expect, it } from "vitest";
import type { AnswerCounts, AnswerEvent, CalculablePart } from "../../api/answersTypes";
import {
  answerWhen,
  autoFollowNotice,
  batchActionLabel,
  batchNotice,
  batchUndoneText,
  bringHint,
  bringLabel,
  broughtText,
  calculableParts,
  clearConfirmText,
  eventOriginLabel,
  eventPrompt,
  groupByBatch,
  historyCut,
  insideAnswersText,
  isStructural,
  originLabel,
  progressDetail,
  progressMain,
  readingOf,
  scoreParts,
  studyHeadline,
  studyNotice,
  undoCountLabel,
  undoneResultText,
} from "./answersStory";

/* O texto das respostas de estudo e do lote do assistente (designer.md §§ 2 e 3). FICTÍCIO. */

const counts = (over: Partial<AnswerCounts> = {}): AnswerCounts => ({ total: 20, answered: 12, mine: 4, by_data: 8, yes: 9, no: 3, unanswered: 8, ...over });
const calc = (over: Partial<CalculablePart> = {}): CalculablePart => ({ rules: 9, yes: 7, no: 1, no_data: 1, ...over });
const data = (c: AnswerCounts, k: CalculablePart = calc(), market: "b3" | "us" = "b3") => ({
  counts: c,
  calculable: k,
  questionnaire: "stocks",
  market,
  score_so_far: c.yes - c.no,
  full_score_range: { min: c.yes - c.no - c.unanswered, max: c.yes - c.no + c.unanswered },
});

describe("a frase-resposta (D2.6)", () => {
  it("sem resposta sua, a do dado público, como antes", () => {
    expect(studyHeadline(data(counts({ answered: 8, mine: 0, by_data: 8, yes: 7, no: 1, unanswered: 12 }), calc({ yes: 7, no: 1 })))).toBe(
      "O dado público responde 8 das suas 9 perguntas ligadas de ação: 7 sim e 1 não.",
    );
    expect(studyHeadline(data(counts({ answered: 3, mine: 0, by_data: 3, yes: 3, no: 0 }), calc({ rules: 3, yes: 3, no: 0, no_data: 0 }), "us"))).toBe(
      "O dado público responde as suas 3 perguntas ligadas de empresa dos EUA: 3 sim e 0 não.",
    );
  });

  it("algumas respondidas, todas e nenhuma", () => {
    expect(studyHeadline(data(counts()))).toBe("12 de 20 perguntas respondidas (4 por você, 8 pelo dado): 9 sim e 3 não.");
    expect(studyHeadline(data(counts({ answered: 20, mine: 12, yes: 15, no: 5, unanswered: 0 })))).toBe("As 20 perguntas respondidas: 15 sim e 5 não. Nota completa +10.");
    expect(studyHeadline(data(counts({ answered: 0, mine: 0, by_data: 0, yes: 0, no: 0, unanswered: 20 }), calc({ yes: 0, no: 0, no_data: 9 })))).toBe(
      "Nenhuma das 20 perguntas respondida ainda.",
    );
  });

  it("a linha de contagem quebra entre as partes, nunca no meio", () => {
    expect(scoreParts(data(counts()))).toEqual(["nota até agora +6", "pode ir de −2 a +14 com as 8 que faltam"]);
    expect(scoreParts(data(counts({ answered: 19, mine: 11, unanswered: 1 })))).toEqual(["nota até agora +6", "pode ir de +5 a +7 com a que falta"]);
    expect(calculableParts(calc())).toEqual(["7 sim", "1 não", "1 sem dado"]);
    expect(calculableParts(calc({ no_data: 0 }))).toEqual(["7 sim", "1 não"]);
  });
});

describe("os avisos", () => {
  it("fora da carteira, seguir antes de responder e as respostas guardadas", () => {
    expect(autoFollowNotice("FORT3", "b3")).toBe("Ao responder, FORT3 entra nos seus seguidos: as respostas ficam guardadas lá.");
    expect(autoFollowNotice("XMPL", "us")).toBe("Ao responder, XMPL entra na sua lista de estudo: as respostas ficam guardadas lá.");
    expect(studyNotice("FORT3", "b3")).toBe(
      "Fora da sua carteira: estas respostas ficam com os seus seguidos e não entram no aporte. Ao adicionar FORT3 à carteira, elas vão junto e viram a nota dele.",
    );
    expect(insideAnswersText(counts())).toBe("Na sua carteira: 12 de 20 perguntas respondidas (4 por você, 8 pelo dado). Aqui a resposta muda a nota do aporte: responda e mude na aba Nota.");
  });

  it("o lote do assistente, o Desfazer e o Refazer", () => {
    const batch = { count: 6, at: "2026-12-09T17:32:00Z" };
    expect(batchNotice(batch, "FORT3")).toBe("O assistente respondeu 6 perguntas de FORT3 em 09/12/2026 às 14:32");
    expect(batchUndoneText(batch)).toBe("As 6 respostas de 09/12 às 14:32 foram desfeitas.");
    expect(batchUndoneText({ ...batch, count: 1 })).toBe("A resposta de 09/12 às 14:32 foi desfeita.");
    expect(undoCountLabel(6)).toBe("Desfazer as 6");
    expect(undoCountLabel(1)).toBe("Desfazer");
    expect(undoneResultText(4, 2)).toBe("4 respostas desfeitas. 2 já tinham mudado de novo e ficaram como estão.");
    expect(clearConfirmText("FORT3", 12)).toBe("Limpar as 12 respostas de FORT3? Dá para desfazer pelo histórico.");
  });
});

describe("origens e histórico", () => {
  const event = (over: Partial<AnswerEvent>): AnswerEvent => ({
    id: "e",
    batch_id: "b",
    at: "2026-12-09T17:32:00Z",
    scope: "study",
    asset_id: null,
    portfolio_id: null,
    market: "b3",
    symbol: "FORT3",
    question_id: "q",
    prompt: "Pergunta fictícia?",
    before: null,
    after: true,
    origin: "app",
    action: "answer",
    client_name: null,
    note: null,
    undone: false,
    ...over,
  });

  it("as palavras fixas da origem", () => {
    expect(originLabel("app", null)).toBe("na tela");
    expect(originLabel("mcp", "Claude")).toBe("via MCP · Claude");
    expect(originLabel("mcp", null)).toBe("via MCP");
    expect(eventOriginLabel(event({ action: "undo" }))).toBe("desfeito na tela");
    expect(eventOriginLabel(event({ action: "undo", origin: "mcp" }))).toBe("desfeito via MCP");
    expect(eventOriginLabel(event({ action: "clear" }))).toBe("limpas na tela");
    expect(eventOriginLabel(event({ action: "from_portfolio" }))).toBe("veio da carteira");
    expect(eventOriginLabel(event({ action: "from_study" }))).toBe("veio do estudo");
    expect(eventPrompt(event({ prompt: null }))).toBe("(pergunta apagada)");
  });

  it("agrupa por lote na ordem em que vêm, e o botão de cada lote", () => {
    const list = [event({ id: "1", batch_id: "x" }), event({ id: "2", batch_id: "x" }), event({ id: "3", batch_id: "y" })];
    expect(groupByBatch(list).map((g) => [g.batchId, g.events.length])).toEqual([
      ["x", 2],
      ["y", 1],
    ]);
    expect(batchActionLabel(list.slice(0, 2))).toBe("Desfazer as 2");
    expect(batchActionLabel([event({ action: "undo" })])).toBe("Refazer");
    expect(batchActionLabel([event({ undone: true })])).toBeNull();
  });

  it("quando: agora no primeiro minuto, com hora pelo assistente e só o dia na tela", () => {
    const now = new Date("2026-12-09T17:32:30Z");
    expect(answerWhen("2026-12-09T17:32:00Z", "app", now)).toBe("agora");
    expect(answerWhen("2026-12-08T13:05:00Z", "mcp", now)).toBe("08/12/2026 10:05");
    expect(answerWhen("2026-12-08T13:05:00Z", "app", now)).toBe("08/12/2026");
    expect(answerWhen(null, "app", now)).toBeNull();
  });
});

describe("o resto", () => {
  it("estrutural é a regra que não se aplica; falta de dado pode chegar", () => {
    expect(isStructural("not_applicable")).toBe(true);
    expect(isStructural("sec_disabled")).toBe(true);
    expect(isStructural("missing_figure")).toBe(false);
    expect(isStructural("pending")).toBe(false);
    expect(isStructural(null)).toBe(false);
  });

  it("a leitura ainda não pronta", () => {
    const blank = (reason: "pending" | "sec_disabled" | "no_sec_data") => ({ auto: { answer: null, reason } });
    expect(readingOf([blank("pending"), blank("pending"), { auto: null }])).toBe("pending");
    expect(readingOf([blank("sec_disabled"), { auto: { answer: true, reason: null } }])).toBe("sec_disabled");
    expect(readingOf([blank("pending"), { auto: { answer: true, reason: null } }])).toBeNull();
    expect(readingOf([{ auto: null }])).toBeNull();
  });

  it("a coluna Questionário e o interruptor do cadastro", () => {
    expect(progressMain({ answered: 12, total: 20, last_answer: null })).toBe("12 de 20");
    expect(progressDetail({ answered: 12, total: 20, last_answer: { origin: "mcp", at: "2026-12-09T17:32:00Z" } })).toBe("via MCP 09/12");
    expect(progressDetail({ answered: 0, total: 20, last_answer: null })).toBe("nenhuma resposta");
    expect(bringLabel(12)).toBe("Levar as minhas 12 respostas do questionário");
    expect(bringHint("FORT3", 6)).toBe("Com elas, FORT3 entra com nota +6 e já recebe aporte pela nota. Sem elas, entra sem nota e fica fora do aporte até você responder.");
    expect(bringHint("FORT3", -2)).toMatch(/^Com elas, FORT3 entra com nota −2 e fica fora do aporte \(nota negativa\)\./);
    expect(broughtText("FORT3", 12)).toBe("FORT3 entrou na carteira com as suas 12 respostas.");
  });
});

describe("o recorte do histórico de respostas, pela ordem", () => {
  it("com mais do que vieram, quais entraram e de quantas; com todas, quantas e em que ordem", () => {
    expect(historyCut("desc", 200, 312)).toBe("As 200 mudanças mais recentes, de 312");
    expect(historyCut("asc", 200, 312)).toBe("As 200 mudanças mais antigas, de 312");
    expect(historyCut("desc", 12, 12)).toBe("12 mudanças, da mais nova para a mais velha");
    expect(historyCut("asc", 12, 12)).toBe("12 mudanças, da mais velha para a mais nova");
  });

  it("com uma mudança só não há ordem a dizer", () => {
    expect(historyCut("desc", 1, 1)).toBeNull();
    expect(historyCut("desc", 0, 0)).toBeNull();
  });
});
