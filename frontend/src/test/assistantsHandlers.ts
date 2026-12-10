import { http, HttpResponse } from "msw";
import type {
  AccessEntry,
  ActivityBatch,
  ActivityPeriod,
  ActivityView,
  AssistantChange,
  AssistantClient,
  AssistantsSettings,
  UndoChangeResult,
} from "../api/assistantsTypes";
import { mcpBatches, undoneByOf } from "./answersFake";
import { followSymbols, releaseSymbol, setFakeCeiling, unfollowSymbols } from "./marketHandlers";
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
  };
}

/** O que o Desfazer do servidor faz no mundo: o contrário da mudança. */
function revert(change: AssistantChange): void {
  const b3 = change.market === "b3";
  switch (change.action) {
    case "follow":
      if (b3) unfollowSymbols([change.symbol]);
      else removeStudyEntry(change.symbol);
      return;
    case "unfollow":
      if (b3) followSymbols([change.symbol]);
      else addStudyEntry(change.symbol, change.asset_class === "us_reits" ? "us_reits" : "intl_stocks");
      return;
    case "add_asset":
      releaseSymbol(change.symbol);
      return;
    case "set_ceiling":
      setFakeCeiling(change.symbol, change.before);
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
    const period = (query.get("period") ?? "7d") as ActivityPeriod;
    const view = viewOf(query.get("view"));
    return HttpResponse.json({
      period,
      view,
      counts: { "7d": count("7d"), "30d": count("30d"), all: count("all") },
      batches: view === "answers" ? batchesOf(period).slice(0, 100) : [],
      accesses: view === "access" ? accessesOf(period).slice(0, 200) : [],
      changes: view === "changes" ? changesOf(period).slice(0, 100) : [],
    });
  }),
  http.get("/api/v1/assistants/changes", ({ request }) => {
    const query = new URL(request.url).searchParams;
    const market = query.get("market");
    const symbol = (query.get("symbol") ?? "").toUpperCase();
    const changes = state.changes.filter((c) => c.market === market && c.symbol === symbol).sort(newestFirst);
    return HttpResponse.json({ changes: changes.slice(0, 20) });
  }),
  http.post("/api/v1/assistants/changes/:id/undo", ({ params }) => {
    const found = state.changes.find((c) => c.id === String(params.id));
    if (!found) return problem(404, "not_found", "nao encontrado");
    return HttpResponse.json(undo(found));
  }),
];
