import { http, HttpResponse } from "msw";
import type {
  AccessEntry,
  ActivityBatch,
  ActivityPeriod,
  ActivityView,
  AssistantChange,
  AssistantClient,
  AssistantsSettings,
  ChangeCeiling,
  UndoChangeResult,
} from "../api/assistantsTypes";
import { mcpBatches, undoneByOf } from "./answersFake";
import { followSymbols, releaseSymbol, setFakeCeiling, unfollowSymbols } from "./marketHandlers";
import { rankOf, readSortQuery, sortedBy, unknownField, validationProblem, type SortKeys, type SortRequest } from "./sortQuery";
import { addStudyEntry, removeStudyEntry } from "./studyListHandlers";

/*
 * Ajustes › Assistentes de IA no banco falso (docs/api.md § Assistentes de IA
 * (MCP)): o MCP do servidor, o interruptor da pessoa, os clientes e a
 * atividade. Os lotes vêm do histórico das respostas (`answersFake.ts`); os
 * acessos e as mudanças (seguir, carteira, teto), de listas que o teste ou a
 * demonstração enche. O Desfazer de uma mudança mexe no mercado, na lista de
 * estudo e no teto falsos, para a página mudar de verdade. O endereço é
 * fictício (`.invalid`): o de verdade só existe na configuração do servidor.
 */

export const FAKE_MCP_URL = "https://mcp.prumo.invalid/mcp";

/** Faz a próxima leitura da atividade com `sort` responder erro (o "Ordenar por" diz "Não deu para ordenar agora."). */
let failingSort = false;

export function failActivitySort(on: boolean): void {
  failingSort = on;
}

type State = {
  server: AssistantsSettings["server"];
  access: AssistantsSettings["access"];
  clients: AssistantClient[];
  accesses: AccessEntry[];
  changes: AssistantChange[];
  /** O "agora" da atividade (os períodos contam a partir dele). */
  now: () => Date;
};

function fresh(): State {
  return {
    server: { enabled: true, url: FAKE_MCP_URL, missing: [] },
    access: { enabled: false, since: null },
    clients: [],
    accesses: [],
    changes: [],
    now: () => new Date(),
  };
}

let state = fresh();

export function resetAssistants(): void {
  state = fresh();
  failingSort = false;
}

/** O servidor sem o MCP: sem endereço, com as variáveis que faltam. */
export function assistantsServerOff(): void {
  state.server = { enabled: false, url: null, missing: ["CF_ACCESS_MCP_AUD", "MCP_PUBLIC_URL"] };
}

export function setAssistantsAccess(enabled: boolean, since: string | null = enabled ? "2026-12-09T12:00:00Z" : null): void {
  state.access = { enabled, since };
}

export function setAssistantClients(clients: AssistantClient[]): void {
  state.clients = clients;
}

export function setAssistantAccesses(accesses: AccessEntry[]): void {
  state.accesses = accesses;
}

/** As mudanças do assistente, em qualquer ordem (o banco falso responde da mais nova). */
export function setAssistantChanges(changes: AssistantChange[]): void {
  state.changes = changes.map((change) => ({ ...change }));
}

export function assistantChanges(): readonly AssistantChange[] {
  return state.changes;
}

export function setAssistantsNow(now: () => Date): void {
  state.now = now;
}

/** Um cliente que já entrou (o nome é o que o assistente informou). */
export function assistantClient(overrides: Partial<AssistantClient> = {}): AssistantClient {
  return {
    id: "oauth:claude-ficticio",
    name: "Claude",
    first_seen: "2026-12-09T12:10:00Z",
    last_seen: "2026-12-09T17:32:00Z",
    answers: 6,
    blocked_at: null,
    ...overrides,
  };
}

/** O id fictício de uma mudança: `00000000-0000-4000-8000-0000000000c1`. */
export function changeId(n: number): string {
  return `00000000-0000-4000-8000-${`c${n}`.padStart(12, "0")}`;
}

/** Uma mudança do assistente: o Claude passou a seguir FORT3 (aberta). */
export function assistantChange(overrides: Partial<AssistantChange> = {}): AssistantChange {
  return {
    id: changeId(1),
    at: "2026-12-10T13:32:00-03:00",
    client_name: "Claude",
    action: "follow",
    market: "b3",
    symbol: "FORT3",
    asset_class: "br_stocks",
    portfolio: null,
    before: null,
    after: null,
    undone: null,
    can_undo: true,
    blocked: null,
    ...overrides,
  };
}

function settings(): AssistantsSettings {
  return { server: state.server, access: state.access, rate_limit_per_minute: 60, access_log_days: 90, clients: state.clients };
}

const DAY = 24 * 3600 * 1000;

function since(period: ActivityPeriod): Date | null {
  if (period === "all") return null;
  return new Date(state.now().getTime() - (period === "7d" ? 7 : 30) * DAY);
}

function batchesOf(period: ActivityPeriod): ActivityBatch[] {
  return mcpBatches(since(period)).flatMap(({ batchId, events }) => {
    const [first] = events;
    if (!first) return [];
    return [
      {
        batch_id: batchId,
        at: first.at,
        client_name: first.client_name,
        market: first.market,
        symbol: first.symbol,
        count: events.length,
        undone: events.every((e) => e.undone),
        undo_batch_id: undoneByOf(batchId),
        events,
      },
    ];
  });
}

function accessesOf(period: ActivityPeriod): AccessEntry[] {
  const from = since(period);
  return state.accesses.filter((a) => from === null || new Date(a.at) >= from);
}

const newestFirst = (a: AssistantChange, b: AssistantChange) => Date.parse(b.at) - Date.parse(a.at);

function changesOf(period: ActivityPeriod): AssistantChange[] {
  const from = since(period);
  return state.changes.filter((c) => from === null || new Date(c.at) >= from).sort(newestFirst);
}

function count(period: ActivityPeriod) {
  const batches = batchesOf(period);
  return {
    answers: batches.reduce((sum, b) => sum + b.count, 0),
    assets: new Set(batches.map((b) => `${b.market}:${b.symbol}`)).size,
    accesses: accessesOf(period).length,
    changes: changesOf(period).length,
    batches: batches.length,
  };
}

/** O que o Desfazer do servidor faz no mundo: o contrário da mudança. */
function revert(change: AssistantChange): void {
  const b3 = change.market === "b3";
  const symbol = change.symbol;
  // As de carteira, metas e livro não tocam o mundo falso destes testes; a de
  // versão mais nova, sem ativo, o servidor nunca desfaz.
  if (symbol === null) return;
  switch (change.action) {
    case "follow":
      if (b3) unfollowSymbols([symbol]);
      else removeStudyEntry(symbol);
      return;
    case "unfollow":
      if (b3) followSymbols([symbol]);
      else addStudyEntry(symbol, change.asset_class === "us_reits" ? "us_reits" : "intl_stocks");
      return;
    case "add_asset":
      releaseSymbol(symbol);
      return;
    case "set_ceiling":
      setFakeCeiling(symbol, change.before as ChangeCeiling | null);
      return;
    case "unknown":
      return;
  }
}

/** `POST /assistants/changes/{id}/undo`, com as regras do servidor (mcp2 § 5.2). */
function undo(change: AssistantChange): UndoChangeResult {
  if (change.undone) return { undone: false, reason: "already_undone", change };
  if (change.blocked) return { undone: false, reason: change.blocked, change };
  revert(change);
  change.undone = { at: new Date().toISOString(), origin: "app" };
  change.can_undo = false;
  change.blocked = null;
  return { undone: true, reason: null, change };
}

/** As chaves de `sort` de cada visão e o sentido sem `direction` (docs/api.md, R4); chave de outra visão é 422. */
const ACTIVITY_KEYS: Record<ActivityView, SortKeys> = {
  answers: { at: "desc", client: "asc", symbol: "asc", count: "desc" },
  access: { at: "desc", client: "asc", symbol: "asc", outcome: "asc" },
  changes: { at: "desc", client: "asc", symbol: "asc", action: "asc" },
};

/** Falha e recusas primeiro, `ok` por último; código desconhecido logo antes do `ok` (a lista do servidor). */
const OUTCOME_ORDER = [
  "failed",
  "refused_blocked",
  "refused_disabled",
  "refused_rate_limit",
  "refused_not_followed",
  "refused_not_held",
  "refused_ambiguous",
  "refused_not_found",
  "refused_invalid",
];
const outcomeRank = (outcome: string) => {
  const at = OUTCOME_ORDER.indexOf(outcome);
  if (at >= 0) return at;
  return outcome === "ok" ? OUTCOME_ORDER.length + 1 : OUTCOME_ORDER.length;
};

/** "Entrou na carteira", "Entrou nos seus seguidos", "Saiu…", "Teto…": a ordem em que as frases começam. */
const ACTION_ORDER = ["add_asset", "follow", "unfollow", "set_ceiling"];

/** Uma visão inteira do período, na ordem pedida (sem ordem, a de sempre), antes do teto; `own` é a chave só desta visão. */
function inOrder<T extends { at: string; client_name: string | null; symbol: string | null }>(
  rows: T[],
  order: SortRequest | null,
  own: (row: T) => string | number | null,
): T[] {
  if (!order) return rows;
  return sortedBy(rows, order.direction, (row) => {
    if (order.sort === "at") return Date.parse(row.at);
    if (order.sort === "client") return row.client_name;
    if (order.sort === "symbol") return row.symbol;
    return own(row);
  });
}

function viewOf(value: string | null): ActivityView {
  return value === "access" || value === "changes" ? value : "answers";
}

const problem = (status: number, code: string, detail: string) =>
  HttpResponse.json({ code, title: detail, detail, status }, { status, headers: { "Content-Type": "application/problem+json" } });

export const assistantsHandlers = [
  http.get("/api/v1/settings/assistants", () => HttpResponse.json(settings())),
  http.put("/api/v1/settings/assistants", async ({ request }) => {
    const body = (await request.json()) as { access_enabled: boolean };
    state.access = { enabled: body.access_enabled, since: body.access_enabled ? new Date().toISOString() : null };
    return HttpResponse.json(settings());
  }),
  http.put("/api/v1/settings/assistants/clients/:id", async ({ params, request }) => {
    const body = (await request.json()) as { blocked: boolean };
    const found = state.clients.find((c) => c.id === decodeURIComponent(String(params.id)));
    if (!found) return problem(404, "not_found", "nao encontrado");
    found.blocked_at = body.blocked ? new Date().toISOString() : null;
    return HttpResponse.json(found);
  }),
  http.get("/api/v1/assistants/activity", ({ request }) => {
    const query = new URL(request.url).searchParams;
    const unknown = unknownField(query, ["period", "view", "sort", "direction"]);
    if (unknown !== null) return validationProblem(unknown);
    const period = (query.get("period") ?? "7d") as ActivityPeriod;
    const view = viewOf(query.get("view"));
    const order = readSortQuery(query, ACTIVITY_KEYS[view]);
    if (order && "error" in order) return validationProblem(order.error);
    if (order && failingSort) return problem(500, "internal", "falso fora do ar");
    // O servidor ordena o período inteiro e só então corta no teto (100 lotes, 200 acessos, 100 mudanças).
    return HttpResponse.json({
      period,
      view,
      counts: { "7d": count("7d"), "30d": count("30d"), all: count("all") },
      batches: view === "answers" ? inOrder(batchesOf(period), order, (b) => b.count).slice(0, 100) : [],
      accesses: view === "access" ? inOrder(accessesOf(period), order, (a) => outcomeRank(a.outcome)).slice(0, 200) : [],
      changes: view === "changes" ? inOrder(changesOf(period), order, (c) => rankOf(ACTION_ORDER, c.action)).slice(0, 100) : [],
    });
  }),
  http.get("/api/v1/assistants/changes", ({ request }) => {
    const query = new URL(request.url).searchParams;
    const market = query.get("market");
    const symbol = (query.get("symbol") ?? "").toUpperCase();
    const changes = state.changes.filter((c) => c.market === market && c.symbol === symbol).sort(newestFirst);
    return HttpResponse.json(changes.slice(0, 20));
  }),
  http.post("/api/v1/assistants/changes/:id/undo", ({ params }) => {
    const found = state.changes.find((c) => c.id === String(params.id));
    if (!found) return problem(404, "not_found", "nao encontrado");
    return HttpResponse.json(undo(found));
  }),
];
