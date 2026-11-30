import { http, HttpResponse, type HttpHandler } from "msw";
import type { B3InstitutionLink, B3InstitutionRequest } from "../api/b3InstitutionsTypes";
import type { PortfolioSummary, UpdatePortfolioRequest } from "../api/portfoliosTypes";
import { ALL_PORTFOLIOS, getScope } from "../api/scope";
import type { PortfolioTaxpayerRequest, Taxpayer } from "../api/taxpayersTypes";
import { allowedInAll, isPersonPath } from "./portfolioRoutes";

/*
 * O prefixo de carteira no banco falso (docs/api.md § Carteiras).
 *
 * A tela pede `/api/v1/portfolios/{pid}/assets`; os handlers de cada área
 * continuam escritos sem prefixo (`/api/v1/assets`). O `forwardScoped` faz o
 * papel do `rewrite_prefix` + `guard` do servidor: confere o `pid` contra as
 * listas do servidor (`portfolioRoutes.ts`) e repassa o pedido sem o prefixo,
 * com a carteira no cabeçalho `x-prumo-portfolio` — quem precisa dela lê com
 * `portfolioOf(request)`. Handler que quer o `pid` na mão usa
 * `scopedPath("/assets")`.
 *
 * O `rejectUnscoped` é a outra metade: com uma carteira escolhida, rota por
 * carteira sem prefixo é engano da tela (um `scoped(...)` esquecido). Esse
 * engano, a rota da pessoa com prefixo e a rota que não vale em "Todas" pedida
 * com `all` ficam em `misrouted`, e o teste falha (`setup.ts` confere depois de
 * cada um).
 */

/** A carteira 1 dos testes (o id da pessoa, como no servidor). */
export const FIRST_PORTFOLIO_ID = "11111111-1111-4111-8111-111111111111";
export const SECOND_PORTFOLIO_ID = "22222222-2222-4222-8222-222222222222";
export const THIRD_PORTFOLIO_ID = "33333333-3333-4333-8333-333333333333";
/** O titular "Eu" tem o id da pessoa. */
export const SELF_TAXPAYER_ID = FIRST_PORTFOLIO_ID;

const PORTFOLIO_HEADER = "x-prumo-portfolio";

/** `scopedPath("/assets")` → `/api/v1/portfolios/:pid/assets` (o `pid` chega em `params.pid`). */
export function scopedPath(path: string): string {
  return `/api/v1/portfolios/:pid${path}`;
}

/** A carteira de um pedido repassado pelo prefixo; sem prefixo, a carteira 1. */
export function portfolioOf(request: Request): string {
  return request.headers.get(PORTFOLIO_HEADER) ?? FIRST_PORTFOLIO_ID;
}

type ScopeState = {
  portfolios: PortfolioSummary[];
  /** `GET /portfolios` manda `can_create` só quando isto é `true`. */
  canCreate: boolean;
  taxpayers: Taxpayer[];
  institutions: B3InstitutionLink[];
  /** Depois da contração: carteira de outro titular (antes, `422 taxpayer_unavailable`). */
  otherTaxpayers: boolean;
  /** Pedidos que erraram o prefixo: o teste falha se sobrar algum. */
  misrouted: string[];
  nextId: number;
};

export const firstPortfolio = (name = "Minha carteira"): PortfolioSummary => ({
  id: FIRST_PORTFOLIO_ID,
  name,
  position: 1,
  first: true,
  taxpayer_id: SELF_TAXPAYER_ID,
  archived: false,
});

export const secondPortfolio = (name = "Reserva", overrides: Partial<PortfolioSummary> = {}): PortfolioSummary => ({
  id: SECOND_PORTFOLIO_ID,
  name,
  position: 2,
  first: false,
  taxpayer_id: SELF_TAXPAYER_ID,
  archived: false,
  ...overrides,
});

function createState(): ScopeState {
  return {
    portfolios: [firstPortfolio()],
    canCreate: false,
    taxpayers: [{ id: SELF_TAXPAYER_ID, name: "Eu", is_self: true }],
    institutions: [],
    otherTaxpayers: false,
    misrouted: [],
    nextId: 1,
  };
}

let state = createState();

export function getScopeState(): ScopeState {
  return state;
}

/** Começa do zero (uma carteira só, como hoje em produção), com o que o teste pedir por cima. */
export function resetScopeState(overrides: Partial<ScopeState> = {}): ScopeState {
  state = { ...createState(), ...overrides };
  return state;
}

/** Duas carteiras fictícias: "Minha carteira" e "Reserva". */
export function useTwoPortfolios(overrides: Partial<ScopeState> = {}): ScopeState {
  return resetScopeState({ portfolios: [firstPortfolio(), secondPortfolio()], ...overrides });
}

const problem = (status: number, code: string, title: string, detail?: string) =>
  HttpResponse.json(
    { type: `urn:prumo:error:${code}`, title, status, code, ...(detail ? { detail } : {}) },
    { status, headers: { "Content-Type": "application/problem+json" } },
  );

const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/;

/** `/api/v1/portfolios/{pid}/…` → o caminho sem prefixo, conferido como o servidor confere. */
const forwardScoped = http.all("/api/v1/portfolios/:pid/*", async ({ request, params }) => {
  const url = new URL(request.url);
  const pid = decodeURIComponent(String(params.pid));
  const rest = url.pathname.slice(`/api/v1/portfolios/${String(params.pid)}`.length);
  if (pid !== ALL_PORTFOLIOS && !UUID.test(pid)) return problem(404, "not_found", "Nao encontrado");
  if (isPersonPath(rest)) {
    state.misrouted.push(`${request.method} ${url.pathname} (rota da pessoa com prefixo)`);
    return problem(404, "not_found", "Nao encontrado");
  }
  if (pid === ALL_PORTFOLIOS && !allowedInAll(request.method, rest)) {
    // Em "Todas" a tela nem oferece o que vale só para uma carteira.
    state.misrouted.push(`${request.method} ${url.pathname} (não vale em "Todas")`);
    return problem(422, "portfolio_required", "Escolha uma carteira", "Esta operacao vale para uma carteira so, nao para todas.");
  }
  if (pid !== ALL_PORTFOLIOS && !state.portfolios.some((p) => p.id === pid)) {
    return problem(404, "not_found", "Nao encontrado");
  }
  const headers = new Headers(request.headers);
  headers.set(PORTFOLIO_HEADER, pid);
  const hasBody = request.method !== "GET" && request.method !== "HEAD";
  try {
    return await fetch(new URL(`/api/v1${rest}${url.search}`, url.origin), {
      method: request.method,
      headers,
      body: hasBody ? await request.arrayBuffer() : undefined,
    });
  } catch {
    // O handler de baixo derrubou a rede (`HttpResponse.error()`): a tela vê a queda, não um 500.
    return HttpResponse.error();
  }
});

/** Rota por carteira sem prefixo, com uma carteira escolhida: um `scoped(...)` esquecido. */
const rejectUnscoped = http.all("/api/v1/*", ({ request }) => {
  if (request.headers.has(PORTFOLIO_HEADER) || getScope() === null) return undefined;
  const path = new URL(request.url).pathname.slice("/api/v1".length);
  if (isPersonPath(path)) return undefined;
  state.misrouted.push(`${request.method} ${path} (rota por carteira sem prefixo)`);
  return problem(500, "internal", "Rota por carteira sem prefixo");
});

/** A chave da corretora, como o servidor grava: sem acento, caixa nem espaço a mais. */
export function institutionKey(name: string): string {
  return name
    .normalize("NFD")
    .replaceAll(/[\u0300-\u036f]/g, "")
    .toLowerCase()
    .trim()
    .replaceAll(/\s+/g, " ");
}

/** Nome de titular: de 1 a 60 letras e único. */
function taxpayerNameProblem(name: string, self: string | null): Response | null {
  const trimmed = name.trim();
  if (trimmed.length === 0 || trimmed.length > 60) return problem(422, "validation_failed", "Dado invalido", "O titular precisa de um nome.");
  if (state.taxpayers.some((t) => t.id !== self && t.name === trimmed)) return problem(409, "taxpayer_name_taken", "Nome repetido");
  return null;
}

function orderedPortfolios(): PortfolioSummary[] {
  return [...state.portfolios].sort((a, b) => a.position - b.position);
}

/** Muda o que veio, como o `PATCH /portfolios/{id}` suposto (ver `portfoliosTypes.ts`). */
function applyPortfolioChange(current: PortfolioSummary, body: UpdatePortfolioRequest): Response | PortfolioSummary {
  const next = { ...current };
  if (body.name !== undefined) {
    const name = body.name.trim();
    if (name.length === 0 || name.length > 60) return problem(422, "validation_failed", "Dado invalido", "O nome tem de 1 a 60 letras.");
    if (state.portfolios.some((p) => p.id !== current.id && p.name === name)) {
      return problem(422, "validation_failed", "Dado invalido", "Ja existe uma carteira com esse nome.");
    }
    next.name = name;
  }
  if (body.archived !== undefined) {
    if (current.first && body.archived) return problem(422, "validation_failed", "Dado invalido", "A carteira 1 nao e arquivada.");
    next.archived = body.archived;
  }
  if (body.position !== undefined) next.position = body.position;
  return next;
}

/** Troca de posição com quem estava no lugar pedido (a ordem continua 1, 2, 3…). */
function movePortfolio(id: string, position: number): void {
  const list = orderedPortfolios();
  const from = list.findIndex((p) => p.id === id);
  const moving = list[from];
  if (!moving) return;
  list.splice(from, 1);
  list.splice(Math.max(0, Math.min(position - 1, list.length)), 0, moving);
  state.portfolios = list.map((p, index) => ({ ...p, position: index + 1 }));
}

const portfolioRoutes: HttpHandler[] = [
  http.get("/api/v1/portfolios", () =>
    HttpResponse.json({ portfolios: orderedPortfolios(), ...(state.canCreate ? { can_create: true } : {}) }),
  ),

  // Hoje o servidor só tem o GET: o POST é 405, como o roteador responde.
  http.post("/api/v1/portfolios", async ({ request }) => {
    if (!state.canCreate) return new HttpResponse(null, { status: 405 });
    const { name } = (await request.json()) as { name: string };
    const created: PortfolioSummary = {
      id: `44444444-4444-4444-8444-${String(state.nextId++).padStart(12, "0")}`,
      name,
      position: state.portfolios.length + 1,
      first: false,
      taxpayer_id: SELF_TAXPAYER_ID,
      archived: false,
    };
    state.portfolios.push(created);
    return HttpResponse.json(created, { status: 201 });
  }),

  http.patch("/api/v1/portfolios/:id", async ({ request, params }) => {
    const current = state.portfolios.find((p) => p.id === params.id);
    if (!current) return problem(404, "not_found", "Nao encontrado");
    const body = (await request.json()) as UpdatePortfolioRequest;
    const next = applyPortfolioChange(current, body);
    if (next instanceof Response) return next;
    state.portfolios = state.portfolios.map((p) => (p.id === next.id ? { ...next, position: p.position } : p));
    if (body.position !== undefined) movePortfolio(next.id, body.position);
    return HttpResponse.json(state.portfolios.find((p) => p.id === next.id));
  }),

  http.get("/api/v1/taxpayers", () =>
    HttpResponse.json({
      taxpayers: state.taxpayers.map((t) => ({
        ...t,
        portfolio_ids: orderedPortfolios()
          .filter((p) => p.taxpayer_id === t.id)
          .map((p) => p.id),
      })),
    }),
  ),

  http.post("/api/v1/taxpayers", async ({ request }) => {
    const { name } = (await request.json()) as { name: string };
    const refused = taxpayerNameProblem(name, null);
    if (refused) return refused;
    const created: Taxpayer = { id: `55555555-5555-4555-8555-${String(state.nextId++).padStart(12, "0")}`, name: name.trim(), is_self: false };
    state.taxpayers.push(created);
    return HttpResponse.json(created, { status: 201 });
  }),

  http.patch("/api/v1/taxpayers/:id", async ({ request, params }) => {
    const current = state.taxpayers.find((t) => t.id === params.id);
    if (!current) return problem(404, "not_found", "Nao encontrado");
    const { name } = (await request.json()) as { name: string };
    const refused = taxpayerNameProblem(name, current.id);
    if (refused) return refused;
    current.name = name.trim();
    return HttpResponse.json(current);
  }),

  http.delete("/api/v1/taxpayers/:id", ({ params }) => {
    const current = state.taxpayers.find((t) => t.id === params.id);
    if (!current) return problem(404, "not_found", "Nao encontrado");
    if (current.is_self) return problem(422, "taxpayer_is_self", "O titular Eu nao sai");
    if (state.portfolios.some((p) => p.taxpayer_id === current.id)) return problem(409, "taxpayer_in_use", "Titular com carteira");
    state.taxpayers = state.taxpayers.filter((t) => t.id !== current.id);
    return new HttpResponse(null, { status: 204 });
  }),

  // O titular da carteira do prefixo (`PUT /portfolios/{pid}/tax/taxpayer`).
  http.put("/api/v1/tax/taxpayer", async ({ request }) => {
    const pid = portfolioOf(request);
    const { taxpayer_id: taxpayerId } = (await request.json()) as PortfolioTaxpayerRequest;
    const taxpayer = taxpayerId === null ? null : state.taxpayers.find((t) => t.id === taxpayerId);
    if (taxpayer === undefined) return problem(422, "validation_failed", "Dado invalido", "Titular desconhecido.");
    // Até a contração, só o "Eu" ou fora do IR.
    if (taxpayer && !taxpayer.is_self && !state.otherTaxpayers) {
      return problem(422, "taxpayer_unavailable", "Titular indisponivel", "Outro titular entra com a versao de contracao.");
    }
    state.portfolios = state.portfolios.map((p) => (p.id === pid ? { ...p, taxpayer_id: taxpayerId } : p));
    return HttpResponse.json({ portfolio_id: pid, taxpayer: taxpayer && { id: taxpayer.id, name: taxpayer.name, is_self: taxpayer.is_self } });
  }),

  http.get("/api/v1/imports/b3/institutions", () => HttpResponse.json({ institutions: state.institutions })),

  http.put("/api/v1/imports/b3/institutions", async ({ request }) => {
    const body = (await request.json()) as B3InstitutionRequest;
    const institution = institutionKey(body.institution);
    if (institution.length === 0) return problem(422, "validation_failed", "Dado invalido", "A corretora precisa de um nome.");
    const others = state.institutions.filter((link) => link.institution !== institution);
    const kept = body.portfolio_id === null ? others : [...others, { institution, portfolio_id: body.portfolio_id }];
    state.institutions = kept.sort((a, b) =>
      a.institution.localeCompare(b.institution),
    );
    return HttpResponse.json({ institutions: state.institutions });
  }),
];

/**
 * Na frente de todos os outros handlers: o prefixo é resolvido antes de
 * qualquer área ver o pedido.
 */
export const scopeHandlers: HttpHandler[] = [forwardScoped, rejectUnscoped, ...portfolioRoutes];
