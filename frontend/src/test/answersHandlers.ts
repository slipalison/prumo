import { http, HttpResponse } from "msw";
import type { AnswerMarket, UndoTarget, UsAnswersClass } from "../api/answersTypes";
import type { AssetClass } from "../api/types";
import { answerEventsFail, answerEventsView, answersView, answerWritesFail, clearAnswers, undoAnswers, writeAnswers, type AnswersContext } from "./answersFake";
import { followSymbols, marketSymbolState } from "./marketHandlers";
import { readSortQuery, unknownField, validationProblem } from "./sortQuery";
import { addStudyEntry, studyEntry } from "./studyListHandlers";

/*
 * As rotas das respostas do questionário no banco falso (docs/api.md §
 * Respostas do questionário). A regra mora em `answersFake.ts`; aqui, quem é o
 * papel (universo, seguido, lista de estudo, carteira) e as respostas HTTP.
 */

const problem = (status: number, code: string, detail: string) =>
  HttpResponse.json({ code, title: detail, detail, status }, { status, headers: { "Content-Type": "application/problem+json" } });

const US_SYMBOL = /^[A-Z][A-Z0-9.-]{0,9}$/;

/** O id do ativo da carteira que tem o papel (`null` fora dela). Quem monta os handlers sabe da carteira. */
export type HeldOf = (market: AnswerMarket, symbol: string) => string | null;

function usClassOf(request: Request, symbol: string): UsAnswersClass {
  const saved = studyEntry(symbol)?.asset_class;
  if (saved) return saved;
  return new URL(request.url).searchParams.get("class") === "us_reits" ? "us_reits" : "intl_stocks";
}

/** O papel do pedido, ou `null` (404): B3 no universo do mercado ou na carteira; EUA com símbolo válido. */
function contextOf(market: AnswerMarket, rawSymbol: string, request: Request, heldOf: HeldOf): AnswersContext | null {
  const symbol = rawSymbol.toUpperCase();
  const assetId = heldOf(market, symbol);
  if (market === "b3") {
    const known = marketSymbolState(symbol);
    if (known.kind === null && assetId === null) return null;
    const assetClass: AssetClass = known.kind === "fund" ? "br_reits" : "br_stocks";
    return { market, symbol, assetClass, followed: known.followed, held: assetId !== null, assetId };
  }
  if (!US_SYMBOL.test(symbol)) return null;
  return { market, symbol, assetClass: usClassOf(request, symbol), followed: studyEntry(symbol) !== undefined, held: assetId !== null, assetId };
}

/** Seguir (B3) ou pôr na lista de estudo (EUA) antes de gravar a primeira resposta. */
function followOnAnswer(ctx: AnswersContext): boolean {
  if (ctx.held || ctx.followed) return false;
  if (ctx.market === "b3") followSymbols([ctx.symbol]);
  else addStudyEntry(ctx.symbol, ctx.assetClass === "us_reits" ? "us_reits" : "intl_stocks");
  return true;
}

function routes(market: AnswerMarket, heldOf: HeldOf) {
  const prefix = market === "us" ? "/api/v1/market/us/:symbol/answers" : "/api/v1/market/assets/:symbol/answers";
  return [
    http.get(prefix, ({ params, request }) => {
      const ctx = contextOf(market, String(params.symbol), request, heldOf);
      return ctx ? HttpResponse.json(answersView(ctx)) : problem(404, "not_found", "nao encontrado");
    }),
    // O histórico só (R5): a única chave é `at`, e `direction` sozinho basta.
    http.get(`${prefix}/events`, ({ params, request }) => {
      const ctx = contextOf(market, String(params.symbol), request, heldOf);
      if (!ctx) return problem(404, "not_found", "nao encontrado");
      const query = new URL(request.url).searchParams;
      const unknown = unknownField(query, market === "us" ? ["class", "sort", "direction"] : ["sort", "direction"]);
      if (unknown !== null) return validationProblem(unknown);
      if (query.get("sort") === null && query.get("direction") !== null) query.set("sort", "at");
      const order = readSortQuery(query, { at: "desc" });
      if (order && "error" in order) return validationProblem(order.error);
      if (answerEventsFail()) return problem(500, "internal", "falso fora do ar");
      return HttpResponse.json(answerEventsView(ctx, order?.direction ?? "desc"));
    }),
    http.post(`${prefix}/clear`, ({ params, request }) => {
      const ctx = contextOf(market, String(params.symbol), request, heldOf);
      if (!ctx) return problem(404, "not_found", "nao encontrado");
      if (ctx.held) return problem(409, "asset_in_portfolio", "Ativo na carteira: responda pela aba Nota.");
      const { cleared, batchId } = clearAnswers(ctx);
      return HttpResponse.json({ cleared, batch_id: batchId });
    }),
    http.put(`${prefix}/:questionId`, async ({ params, request }) => {
      const ctx = contextOf(market, String(params.symbol), request, heldOf);
      if (!ctx) return problem(404, "not_found", "nao encontrado");
      if (ctx.held) return problem(409, "asset_in_portfolio", "Ativo na carteira: responda pela aba Nota.");
      if (answerWritesFail()) return problem(500, "internal", "falso fora do ar");
      const body = (await request.json()) as { answer: boolean | null };
      const followedNow = followOnAnswer(ctx);
      const { batchId, eventId } = writeAnswers(ctx, [{ questionId: String(params.questionId), answer: body.answer }], {
        origin: "app",
        action: "answer",
        clientName: null,
        note: null,
      });
      return HttpResponse.json({ followed_now: followedNow, event_id: eventId, batch_id: batchId });
    }),
  ];
}

/** Os handlers das respostas; `heldOf` diz se o papel está na carteira (e o id do ativo). */
export function answersHandlers(heldOf: HeldOf) {
  return [
    ...routes("b3", heldOf),
    ...routes("us", heldOf),
    http.post("/api/v1/market/answers/undo", async ({ request }) => {
      const body = (await request.json()) as UndoTarget;
      const result = undoAnswers(body);
      if (result.status === 404) return problem(404, "not_found", "nao encontrado");
      if (result.status === 409) return problem(409, "answer_changed", "A resposta mudou de novo depois desta mudanca.");
      return HttpResponse.json({ undone: result.undone, skipped: result.skipped, batch_id: result.batchId });
    }),
  ];
}

/**
 * O assistente responde pelo MCP (o teste e a demonstração simulam a chamada
 * da ferramenta): um lote só, marcado `mcp`, com o nome do cliente.
 */
export function simulateMcpAnswers(
  ctx: AnswersContext,
  answers: ReadonlyArray<{ questionId: string; answer: boolean | null }>,
  clientName: string | null,
  at?: string,
  note: string | null = null,
): string | null {
  return writeAnswers(ctx, answers, { origin: "mcp", action: "answer", clientName, note, at }).batchId;
}
