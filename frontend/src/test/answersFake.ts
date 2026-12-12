import type {
  AnswerEvent,
  AnswerMarket,
  AnswerOrigin,
  AnswerQuestion,
  AssetAnswers,
  DataAnswer,
  McpBatch,
  MyAnswer,
  QuestionnaireProgress,
  UndoTarget,
} from "../api/answersTypes";
import type { Evidence } from "../api/autoAnswersTypes";
import type { AssetClass } from "../api/types";
import { isStructural } from "../features/answers/answersStory";

/*
 * As respostas do questionário pelo símbolo, no banco falso (testes e
 * demonstração), com a regra do contrato (docs/api.md § Respostas do
 * questionário): respostas de estudo por mercado e símbolo, as da carteira do
 * papel que está nela, o histórico com antes e depois, a origem e o lote, e o
 * Desfazer de uma mudança ou de um lote. As perguntas são **fictícias** ("Pergunta
 * fictícia 3"): o texto real só existe no banco de cada pessoa.
 */

type FakeQuestion = Omit<AnswerQuestion, "mine" | "effective" | "last_event_id">;

const COMPUTED = "2026-12-08T10:00:00Z";

function evidence(source: Evidence["source"], facts: Evidence["facts"], reason: Evidence["reason"] = null): Evidence {
  return { source, period: reason ? null : { from: "2021", to: "2025" }, facts, reason };
}

function data(answer: boolean | null, ev: Evidence): DataAnswer {
  return { answer, reason: ev.reason, evidence: ev, computed_at: COMPUTED };
}

function question(id: string, checklist: string, order: number, rule: string | null, auto: DataAnswer | null): FakeQuestion {
  return { question_id: id, checklist, order, prompt: `Pergunta fictícia ${order}${checklist === "real_estate" ? " de fundo" : ""}?`, rule, rule_label: rule, auto };
}

/** O questionário de empresas fictício: 4 perguntas com regra (duas respondidas pelo dado) e 4 que só a pessoa responde. */
function stockQuestions(): FakeQuestion[] {
  return [
    question("q-s1", "stocks", 1, "roe_above_5_history", data(true, evidence("cvm_annual", [{ label: "ROE médio", value: "0.162", unit: "percent", key: true }]))),
    question("q-s2", "stocks", 2, "net_debt_ebitda_below_2_5y", data(true, evidence("cvm_annual", [{ label: "Dívida líquida/EBITDA mais alta", value: "1.4", unit: "multiple", key: true }]))),
    question("q-s3", "stocks", 3, "growth_5y_above_5", data(null, evidence("cvm_annual", [], "missing_figure"))),
    question("q-s4", "stocks", 4, "state_control", data(null, evidence("cvm_registry", [], "not_applicable"))),
    question("q-s5", "stocks", 5, null, null),
    question("q-s6", "stocks", 6, null, null),
    question("q-s7", "stocks", 7, null, null),
    question("q-s8", "stocks", 8, null, null),
  ];
}

/** O de imóveis: 2 com regra (um Sim, um Não pelo dado) e 4 que só a pessoa responde. */
function fundQuestions(): FakeQuestion[] {
  return [
    question("q-r1", "real_estate", 1, "vacancy_below_10", data(true, evidence("cvm_fund_quarterly", [{ label: "Vacância física", value: "0.04", unit: "percent", key: true }]))),
    question("q-r2", "real_estate", 2, "price_to_book_below_1", data(false, evidence("cvm_fund_monthly", [{ label: "P/VP", value: "1.08", unit: "multiple", key: true }]))),
    question("q-r3", "real_estate", 3, null, null),
    question("q-r4", "real_estate", 4, null, null),
    question("q-r5", "real_estate", 5, null, null),
    question("q-r6", "real_estate", 6, null, null),
  ];
}

export function fakeQuestions(questionnaire: string): FakeQuestion[] {
  return questionnaire === "real_estate" ? fundQuestions() : stockQuestions();
}

/** O questionário pela classe: FII e REIT usam o de imóveis; o resto, o de empresas. */
export function questionnaireOf(assetClass: AssetClass): string {
  return assetClass === "br_reits" || assetClass === "us_reits" ? "real_estate" : "stocks";
}

type Stored = MyAnswer;
type StoredEvent = AnswerEvent & { undoneBy: string | null };

/**
 * O ativo da carteira no banco falso da carteira: as perguntas do questionário
 * dele e as respostas que a aba Nota mostra. Com ele, a resposta do assistente
 * num ativo da carteira aparece na aba Nota, como no servidor.
 */
export type PortfolioSource = {
  questions: (assetId: string) => FakeQuestion[] | null;
  answers: (assetId: string) => Record<string, boolean | null> | null;
  setAnswer: (assetId: string, questionId: string, answer: boolean | null) => void;
};

const NO_SOURCE: PortfolioSource = { questions: () => null, answers: () => null, setAnswer: () => undefined };
let source: PortfolioSource = NO_SOURCE;

/** Liga as respostas da carteira ao banco falso da carteira (o `handlers.ts` faz isso). */
export function setPortfolioSource(next: PortfolioSource): void {
  source = next;
}

type State = {
  /** `b3:FORT3` → pergunta → resposta. */
  study: Map<string, Map<string, Stored>>;
  portfolio: Map<string, Map<string, Stored>>;
  /** Do mais velho para o mais novo. */
  events: StoredEvent[];
  next: number;
  /** A escrita falha (o teste do "Não consegui gravar"). */
  failingWrites: boolean;
  /** A leitura do histórico com ordem falha (o teste do "Não deu para ordenar agora."). */
  failingEvents: boolean;
};

function fresh(): State {
  return { study: new Map(), portfolio: new Map(), events: [], next: 1, failingWrites: false, failingEvents: false };
}

let state = fresh();

export function resetAnswers(): void {
  state = fresh();
}

export function failAnswerWrites(on: boolean): void {
  state.failingWrites = on;
}

export function answerWritesFail(): boolean {
  return state.failingWrites;
}

export function failAnswerEvents(on: boolean): void {
  state.failingEvents = on;
}

export function answerEventsFail(): boolean {
  return state.failingEvents;
}

const keyOf = (market: AnswerMarket, symbol: string) => `${market}:${symbol}`;

function bucket(map: Map<string, Map<string, Stored>>, key: string): Map<string, Stored> {
  let found = map.get(key);
  if (!found) {
    found = new Map();
    map.set(key, found);
  }
  return found;
}

/** Onde as respostas de um lado ficam: um mapa (estudo) ou o ativo da carteira, com a origem de cada uma ao lado. */
type Store = {
  get: (questionId: string) => Stored | undefined;
  set: (questionId: string, value: Stored | null) => void;
  entries: () => Array<[string, Stored]>;
};

function mapStore(map: Map<string, Stored>): Store {
  return {
    get: (q) => map.get(q),
    set: (q, value) => {
      if (value === null) map.delete(q);
      else map.set(q, value);
    },
    entries: () => [...map.entries()],
  };
}

/** A resposta salva no ativo da carteira, com a origem guardada aqui (mudada na aba Nota, vale "na tela"). */
function portfolioStore(meta: Map<string, Stored>, assetId: string, saved: Record<string, boolean | null>): Store {
  const read = (q: string): Stored | undefined => {
    const answer = source.answers(assetId)?.[q] ?? saved[q];
    if (typeof answer !== "boolean") return undefined;
    const known = meta.get(q);
    return known?.answer === answer ? known : { answer, origin: "app", client_name: null, note: null, at: null };
  };
  return {
    get: read,
    set: (q, value) => {
      source.setAnswer(assetId, q, value?.answer ?? null);
      if (value === null) meta.delete(q);
      else meta.set(q, value);
    },
    entries: () =>
      Object.keys(source.answers(assetId) ?? {}).flatMap((q) => {
        const found = read(q);
        return found ? [[q, found] as [string, Stored]] : [];
      }),
  };
}

function storeOf(scope: "study" | "portfolio", market: AnswerMarket, symbol: string, assetId: string | null): Store {
  const key = keyOf(market, symbol);
  if (scope === "study") return mapStore(bucket(state.study, key));
  const saved = assetId ? source.answers(assetId) : null;
  if (assetId && saved) return portfolioStore(bucket(state.portfolio, `${key}:${assetId}`), assetId, saved);
  return mapStore(bucket(state.portfolio, key));
}

/** As perguntas de quem responde: as do ativo da carteira (o banco da carteira), ou as fictícias do questionário. */
function questionsFor(ctx: Pick<AnswersContext, "held" | "assetId" | "assetClass">): FakeQuestion[] {
  const fromPortfolio = ctx.held && ctx.assetId ? source.questions(ctx.assetId) : null;
  return fromPortfolio ?? fakeQuestions(questionnaireOf(ctx.assetClass));
}

function id(prefix: string): string {
  state.next += 1;
  return `${prefix}-${state.next}`;
}

/** De quem é a resposta: o papel na carteira (as da carteira) ou fora dela (as de estudo). */
export type AnswersContext = {
  market: AnswerMarket;
  symbol: string;
  assetClass: AssetClass;
  followed: boolean;
  held: boolean;
  assetId: string | null;
};

type Change = { questionId: string; prompt: string | null; before: boolean | null; after: boolean | null; scope: "study" | "portfolio" };

type BatchMeta = { origin: AnswerOrigin; action: AnswerEvent["action"]; clientName: string | null; note: string | null; at?: string };

/** Grava um lote de mudanças no histórico (a mesma resposta de antes não entra). */
function record(ctx: Pick<AnswersContext, "market" | "symbol" | "assetId">, changes: readonly Change[], meta: BatchMeta): string | null {
  const real = changes.filter((c) => c.before !== c.after);
  if (real.length === 0) return null;
  const batch = id("batch");
  const at = meta.at ?? new Date().toISOString();
  for (const change of real) {
    state.events.push({
      id: id("ev"),
      batch_id: batch,
      at,
      scope: change.scope,
      asset_id: change.scope === "portfolio" ? ctx.assetId : null,
      portfolio_id: change.scope === "portfolio" ? "11111111-1111-4111-8111-111111111111" : null,
      market: ctx.market,
      symbol: ctx.symbol,
      question_id: change.questionId,
      prompt: change.prompt,
      before: change.before,
      after: change.after,
      origin: meta.origin,
      action: meta.action,
      client_name: meta.clientName,
      note: meta.note,
      undone: false,
      undoneBy: null,
    });
  }
  return batch;
}

function promptOf(questions: readonly FakeQuestion[], questionId: string): string | null {
  return questions.find((q) => q.question_id === questionId)?.prompt ?? null;
}

function setStored(target: Store, questionId: string, value: boolean | null, meta: BatchMeta, at: string): void {
  target.set(questionId, value === null ? null : { answer: value, origin: meta.origin, client_name: meta.clientName, note: meta.note, at });
}

/**
 * Responde uma ou mais perguntas de uma vez (um lote): a tela manda uma por
 * pedido; o assistente, várias. Na carteira, grava nas respostas do ativo
 * (é o que o assistente pode fazer; a tela recebe 409 antes de chegar aqui).
 */
export function writeAnswers(ctx: AnswersContext, answers: ReadonlyArray<{ questionId: string; answer: boolean | null }>, meta: BatchMeta): { batchId: string | null; eventId: string | null } {
  const questions = questionsFor(ctx);
  const scope = ctx.held ? "portfolio" : "study";
  const target = storeOf(scope, ctx.market, ctx.symbol, ctx.assetId);
  const at = meta.at ?? new Date().toISOString();
  const changes = answers.map(({ questionId, answer }) => ({
    questionId,
    prompt: promptOf(questions, questionId),
    before: target.get(questionId)?.answer ?? null,
    after: answer,
    scope,
  })) satisfies Change[];
  const batchId = record(ctx, changes, { ...meta, at });
  for (const { questionId, answer } of answers) setStored(target, questionId, answer, meta, at);
  const eventId = batchId ? (state.events.findLast((e) => e.batch_id === batchId)?.id ?? null) : null;
  return { batchId, eventId };
}

/** Limpa todas as respostas de estudo do papel, num lote. */
export function clearAnswers(ctx: AnswersContext): { cleared: number; batchId: string | null } {
  const questions = questionsFor(ctx);
  const target = storeOf("study", ctx.market, ctx.symbol, null);
  const changes: Change[] = target.entries().map(([questionId, stored]) => ({
    questionId,
    prompt: promptOf(questions, questionId),
    before: stored.answer,
    after: null,
    scope: "study",
  }));
  const batchId = record(ctx, changes, { origin: "app", action: "clear", clientName: null, note: null });
  for (const change of changes) target.set(change.questionId, null);
  return { cleared: changes.length, batchId };
}

/** Desfaz uma mudança ou um lote; a pergunta que já mudou de novo fica (`skipped`; com `event_id`, 409). */
export function undoAnswers(what: UndoTarget): { status: 200 | 404 | 409; undone: number; skipped: number; batchId: string | null } {
  const picked = "event_id" in what ? state.events.filter((e) => e.id === what.event_id) : state.events.filter((e) => e.batch_id === what.batch_id);
  if (picked.length === 0) return { status: 404, undone: 0, skipped: 0, batchId: null };
  const first = picked[0];
  if (!first) return { status: 404, undone: 0, skipped: 0, batchId: null };
  const storeFor = (e: StoredEvent) => storeOf(e.scope, e.market, e.symbol, e.asset_id);
  const doable = picked.filter((e) => e.question_id !== null && (storeFor(e).get(e.question_id)?.answer ?? null) === e.after);
  if ("event_id" in what && doable.length === 0) return { status: 409, undone: 0, skipped: 1, batchId: null };
  const changes: Change[] = doable.map((e) => ({ questionId: e.question_id ?? "", prompt: e.prompt, before: e.after, after: e.before, scope: e.scope }));
  const meta: BatchMeta = { origin: "app", action: "undo", clientName: null, note: null };
  const batchId = record({ market: first.market, symbol: first.symbol, assetId: first.asset_id }, changes, meta);
  const at = new Date().toISOString();
  for (const e of doable) {
    setStored(storeFor(e), e.question_id ?? "", e.before, meta, at);
    e.undoneBy = batchId;
  }
  return { status: 200, undone: doable.length, skipped: picked.length - doable.length, batchId };
}

/** Leva as respostas de estudo para o ativo novo da carteira (o interruptor do cadastro). */
export function copyStudyToPortfolio(market: AnswerMarket, symbol: string, assetId: string): number {
  const study = storeOf("study", market, symbol, null).entries();
  if (study.length === 0) return 0;
  const target = storeOf("portfolio", market, symbol, assetId);
  const changes: Change[] = study.map(([questionId, stored]) => ({
    questionId,
    prompt: null,
    before: target.get(questionId)?.answer ?? null,
    after: stored.answer,
    scope: "portfolio",
  }));
  record({ market, symbol, assetId }, changes, { origin: "app", action: "from_study", clientName: null, note: null });
  for (const [questionId, stored] of study) target.set(questionId, { ...stored });
  return study.length;
}

const SEVEN_DAYS = 7 * 24 * 3600 * 1000;

function latestMcpBatch(market: AnswerMarket, symbol: string, now: Date): McpBatch | null {
  const mine = state.events.filter((e) => e.market === market && e.symbol === symbol && e.origin === "mcp" && e.action === "answer");
  const last = mine.at(-1);
  if (!last || now.getTime() - new Date(last.at).getTime() > SEVEN_DAYS) return null;
  const batch = mine.filter((e) => e.batch_id === last.batch_id);
  const undoneBy = batch.find((e) => e.undoneBy !== null)?.undoneBy ?? null;
  return {
    batch_id: last.batch_id,
    at: last.at,
    client_name: last.client_name,
    count: batch.length,
    undone: batch.every((e) => e.undoneBy !== null),
    undo_batch_id: undoneBy,
  };
}

function eventsOf(market: AnswerMarket, symbol: string): AnswerEvent[] {
  return state.events
    .filter((e) => e.market === market && e.symbol === symbol)
    .map(({ undoneBy, ...event }) => ({ ...event, undone: undoneBy !== null }))
    .reverse();
}

/** `GET …/answers`: o questionário inteiro com a resposta de cada pergunta, as contagens e o histórico. */
export function answersView(ctx: AnswersContext, now: Date = new Date()): AssetAnswers {
  const questionnaire = questionnaireOf(ctx.assetClass);
  const mineStore = storeOf(ctx.held ? "portfolio" : "study", ctx.market, ctx.symbol, ctx.assetId);
  const events = eventsOf(ctx.market, ctx.symbol);
  const questions: AnswerQuestion[] = questionsFor(ctx).map((q) => {
    const mine = mineStore.get(q.question_id) ?? null;
    const auto = q.auto?.answer ?? null;
    return {
      ...q,
      mine,
      effective: mine?.answer ?? auto,
      last_event_id: events.find((e) => e.question_id === q.question_id && e.scope === (ctx.held ? "portfolio" : "study"))?.id ?? null,
    };
  });
  const mineCount = questions.filter((q) => q.mine).length;
  const byData = questions.filter((q) => !q.mine && q.effective !== null).length;
  const yes = questions.filter((q) => q.effective === true).length;
  const no = questions.filter((q) => q.effective === false).length;
  const answered = mineCount + byData;
  const unanswered = questions.length - answered;
  const score = yes - no;
  const ruled = questions.filter((q) => q.auto && !isStructural(q.auto.reason));
  const calcYes = ruled.filter((q) => q.auto?.answer === true).length;
  const calcNo = ruled.filter((q) => q.auto?.answer === false).length;
  return {
    symbol: ctx.symbol,
    market: ctx.market,
    asset_class: ctx.assetClass,
    questionnaire,
    followed: ctx.followed,
    in_portfolio: ctx.held,
    asset_id: ctx.held ? ctx.assetId : null,
    auto_follow_on_answer: !ctx.held && !ctx.followed,
    questions,
    counts: { total: questions.length, answered, mine: mineCount, by_data: byData, yes, no, unanswered },
    score_so_far: score,
    full_score_range: { min: score - unanswered, max: score + unanswered },
    calculable: { rules: ruled.length, yes: calcYes, no: calcNo, no_data: ruled.length - calcYes - calcNo },
    latest_mcp_batch: latestMcpBatch(ctx.market, ctx.symbol, now),
    events_total: events.length,
    events: events.slice(0, 200),
  };
}

/**
 * `GET …/answers/events?direction=`: o histórico só, por data, no sentido
 * pedido (`e.at desc, e.id desc`, ou o contrário), até 200; `events_total`
 * conta todas. Do mais velho primeiro, as 200 mais antigas.
 */
export function answerEventsView(ctx: Pick<AnswersContext, "market" | "symbol">, direction: "asc" | "desc"): { events: AnswerEvent[]; events_total: number } {
  const newestFirst = eventsOf(ctx.market, ctx.symbol);
  const events = direction === "asc" ? newestFirst.toReversed() : newestFirst;
  return { events: events.slice(0, 200), events_total: events.length };
}

/** O andamento na linha de Seguidos e da lista de estudo (`null` na carteira). */
export function progressOf(market: AnswerMarket, symbol: string, assetClass: AssetClass, held: boolean): QuestionnaireProgress | null {
  if (held) return null;
  const view = answersView({ market, symbol, assetClass, followed: true, held: false, assetId: null });
  const last = state.events.filter((e) => e.market === market && e.symbol === symbol && e.scope === "study").at(-1);
  return {
    answered: view.counts.answered,
    total: view.counts.total,
    unanswered: view.counts.unanswered,
    score_so_far: view.score_so_far,
    full_score_range: view.full_score_range,
    last_answer: last ? { origin: last.origin, at: last.at } : null,
  };
}

/** Os lotes do assistente de todos os papéis, do mais novo (a atividade de Ajustes › Assistentes de IA). */
export function mcpBatches(since: Date | null): Array<{ batchId: string; events: AnswerEvent[] }> {
  const mcp = state.events.filter((e) => e.origin === "mcp" && (since === null || new Date(e.at) >= since));
  const ids = [...new Set(mcp.map((e) => e.batch_id))].reverse();
  const batches = ids.map((batchId) => ({
    batchId,
    events: mcp.filter((e) => e.batch_id === batchId).map(({ undoneBy, ...event }) => ({ ...event, undone: undoneBy !== null })),
  }));
  // Pela hora do lote, como no servidor (a demonstração grava lotes com hora no passado, fora de ordem).
  const at = (batch: (typeof batches)[number]) => batch.events[0]?.at ?? "";
  return batches.sort((x, y) => at(y).localeCompare(at(x)));
}

/** Quem desfez um lote (o "Refazer" da atividade). */
export function undoneByOf(batchId: string): string | null {
  return state.events.find((e) => e.batch_id === batchId && e.undoneBy !== null)?.undoneBy ?? null;
}
