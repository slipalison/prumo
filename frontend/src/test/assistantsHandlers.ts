import { http, HttpResponse } from "msw";
import type { AccessEntry, ActivityBatch, ActivityPeriod, AssistantClient, AssistantsSettings } from "../api/assistantsTypes";
import { mcpBatches, undoneByOf } from "./answersFake";

/*
 * Ajustes › Assistentes de IA no banco falso (docs/api.md § Assistentes de IA
 * (MCP)): o MCP do servidor, o interruptor da pessoa, os clientes e a
 * atividade. Os lotes vêm do histórico das respostas (`answersFake.ts`); os
 * acessos, de uma lista que o teste ou a demonstração enche. O endereço é
 * fictício (`.invalid`): o de verdade só existe na configuração do servidor.
 */

export const FAKE_MCP_URL = "https://mcp.prumo.invalid/mcp";

type State = {
  server: AssistantsSettings["server"];
  access: AssistantsSettings["access"];
  clients: AssistantClient[];
  accesses: AccessEntry[];
  /** O "agora" da atividade (os períodos contam a partir dele). */
  now: () => Date;
};

function fresh(): State {
  return {
    server: { enabled: true, url: FAKE_MCP_URL, missing: [] },
    access: { enabled: false, since: null },
    clients: [],
    accesses: [],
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

function count(period: ActivityPeriod) {
  const batches = batchesOf(period);
  return {
    answers: batches.reduce((sum, b) => sum + b.count, 0),
    assets: new Set(batches.map((b) => `${b.market}:${b.symbol}`)).size,
    accesses: accessesOf(period).length,
  };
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
    const view = query.get("view") === "access" ? "access" : "answers";
    return HttpResponse.json({
      period,
      view,
      counts: { "7d": count("7d"), "30d": count("30d"), all: count("all") },
      batches: view === "answers" ? batchesOf(period).slice(0, 100) : [],
      accesses: view === "access" ? accessesOf(period).slice(0, 200) : [],
    });
  }),
];
