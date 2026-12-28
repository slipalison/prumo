import { http, HttpResponse, type HttpHandler } from "msw";
import type { AssetMovement, MarketMovements, MovementNote, NewsScope, NewsWindow, Reading, SessionState, UncoveredCount } from "../api/movementTypes";
import { coverageOf, CRASH, daysOf, isSession, LAST_SESSION, liveOf, movementOf, paperOf, sessionsUntil, type LiveSeed } from "./movementFake";
import { marketMovements, portfolioMovement, type MarketOptions } from "./movementMarket";
import { fakeMovementNews, type NewsMode } from "./movementNewsFake";

/*
 * As rotas do movimento do preço no banco falso (docs/api.md § Movimentos), com
 * os momentos do dia e as falhas que a demonstração e os testes pedem.
 */

/** Um momento do dia, com o que muda em cada tela. */
export type MovementScenario = {
  session_state: SessionState;
  live?: LiveSeed;
  /** O papel que ninguém seguia: em que resposta o preço dele chega. Sem isto, não chega nunca. */
  priceAtAnswer?: number;
  /** Papéis sem nenhum negócio hoje. */
  silentToday?: readonly string[];
  /** O provento ou o evento que entrou na abertura de hoje. */
  notesToday?: Readonly<Record<string, MovementNote[]>>;
  news?: NewsMode;
  /** Nenhum papel fora do comum no último pregão. */
  quiet?: boolean;
  /** Um setor com variação e sem volume. */
  sectorWithoutVolume?: boolean;
  owned?: readonly string[];
  covered?: number;
  uncovered?: UncoveredCount[];
};

const state = (over: Partial<SessionState> = {}): SessionState => ({ state: "idle", today: "2026-12-23", closure: null, last_session: LAST_SESSION, computing: null, ...over });

const OWNED = ["FORT3", "FAKE11", "ALFA4", "HOLD4", "AERF3", "HIBR11", "FOFS11", "SOLO3", "PAPL11"];
const UNCOVERED: UncoveredCount[] = [
  { coverage: "etf", count: 2 },
  { coverage: "crypto", count: 1 },
  { coverage: "other", count: 2 },
];

/** A quarta, 23/12/2026, antes da abertura: o último pregão é o calmo de 22/12. */
export const CALM: MovementScenario = { session_state: state() };

const OPEN = state({ state: "open" });
const AT = "2026-12-23T14:32:00-03:00";

export const MOVEMENT_SCENARIOS = {
  calmo: CALM,
  extremo: { session_state: state({ today: "2026-10-27", last_session: CRASH }) },
  andamento: { session_state: OPEN, live: { status: "live", as_of: AT, change: 1.35, ratio: 0.42 }, notesToday: { FAKE11: [{ type: "ex_income", amount: 0.8 }] } },
  "andamento-acima": { session_state: OPEN, live: { status: "live", as_of: AT, change: -5.05, ratio: 1.6 } },
  "sem-negocio-hoje": { session_state: OPEN, live: { status: "live", as_of: AT, change: 1.35, ratio: 0.42 }, silentToday: ["FAKE11"] },
  "sem-conexao": { session_state: OPEN, live: { status: "offline", as_of: "2026-12-23T13:10:00-03:00", change: 0.7, ratio: 0.31 } },
  "comecou-agora": { session_state: OPEN, live: { status: "not_tracked", as_of: AT, change: 1.35, ratio: 0.42 }, priceAtAnswer: 3 },
  "preco-nao-chega": { session_state: OPEN, live: { status: "not_tracked", as_of: AT } },
  "a-caminho": { session_state: state({ state: "awaiting_file" }), live: { status: "live", as_of: "2026-12-23T18:05:00-03:00", change: -5.05, ratio: 1.3 } },
  atrasado: { session_state: state({ state: "awaiting_file", last_session: "2026-12-21" }), live: { status: "live", as_of: "2026-12-22T18:05:00-03:00", change: -2.1, ratio: 1.1 } },
  sabado: { session_state: state({ today: "2026-12-19", closure: "weekend", last_session: "2026-12-18" }) },
  feriado: { session_state: state({ today: "2026-12-25", closure: "christmas", last_session: "2026-12-23" }) },
  "primeiro-uso": { session_state: state({ last_session: null, computing: { sessions_read: 34, sessions_needed: 60 } }) },
  ninguem: { session_state: state(), quiet: true },
  "setor-sem-volume": { session_state: state(), sectorWithoutVolume: true },
  "meus-nenhum": { session_state: state(), owned: ["ALFA4", "HOLD4", "AERF3", "SOLO3", "HIBR11", "FOFS11", "PAPL11"], covered: 9 },
  "meus-oito": { session_state: state(), owned: ["FORT3", "DELT3", "GAMA11", "BETA3", "CURT3", "FAKE11", "ALFA4", "HOLD4", "AERF3"], covered: 14 },
  "sem-carteira": { session_state: state(), owned: [], covered: 0, uncovered: [] },
  "sem-comunicado": { session_state: state(), news: "none" },
  "noticia-buscando": { session_state: state(), news: "searching" },
  "comunicado-buscando": { session_state: state(), news: "documents-searching" },
  "noticia-falhou": { session_state: state(), news: "failed" },
  "noticia-antiga": { session_state: state(), news: "old" },
  "muitas-noticias": { session_state: state(), news: "many" },
} satisfies Record<string, MovementScenario>;

let scenario: MovementScenario = CALM;
const failing = { asset: false, news: false, market: false, portfolio: false };
/** Os pregões e as janelas que a tela pediu, na ordem de chegada. */
export const movementRequests: { market: Array<string | null>; news: string[]; asset: string[] } = { market: [], news: [], asset: [] };
/** Quantas vezes o preço de hoje de cada papel já foi pedido neste momento. */
const liveAnswers = new Map<string, number>();

export function setMovementScenario(next: keyof typeof MOVEMENT_SCENARIOS | MovementScenario) {
  scenario = typeof next === "string" ? MOVEMENT_SCENARIOS[next] : next;
  liveAnswers.clear();
}

/** O momento do dia que vale agora. */
export const currentScenario = (): MovementScenario => scenario;

/** Faz falhar cada leitura (500, até `resetMovement`). */
export function failMovement(over: Partial<typeof failing>) {
  Object.assign(failing, over);
}

export function resetMovement() {
  setMovementScenario(CALM);
  Object.assign(failing, { asset: false, news: false, market: false, portfolio: false });
  movementRequests.market = [];
  movementRequests.news = [];
  movementRequests.asset = [];
}

const problem = (status: number, code: string, detail: string) => HttpResponse.json({ code, title: "", detail, status }, { status });

function options(): MarketOptions {
  return {
    last: scenario.session_state.last_session ?? LAST_SESSION,
    quiet: scenario.quiet,
    sectorWithoutVolume: scenario.sectorWithoutVolume,
    owned: scenario.owned ?? OWNED,
    covered: scenario.covered ?? 9,
    uncovered: scenario.uncovered ?? UNCOVERED,
  };
}

/** O pregão de agora do banco falso, para as altas e baixas da bolsa (`moversHandlers.ts`). */
export function currentMarket(): MarketMovements {
  const { session_state } = scenario;
  return marketMovements(session_state, session_state.last_session, options());
}

/** O que `GET /market/assets/{symbol}` ganha: o nome da leitura do último pregão. */
export function movementBrief(symbol: string): { movement: { session: string; reading: Reading } | null; session_state: SessionState } {
  const { session_state } = scenario;
  if (session_state.last_session === null || coverageOf(symbol) !== "covered") return { movement: null, session_state };
  const day = daysOf(symbol, session_state.last_session).at(-1);
  return { movement: day ? { session: day.session, reading: day.reading } : null, session_state };
}

/** O estado do preço nesta resposta: o papel que ninguém seguia passa a tê-lo na resposta combinada. */
function liveStatus(symbol: string, { status }: LiveSeed): LiveSeed["status"] {
  const answer = (liveAnswers.get(symbol) ?? 0) + 1;
  liveAnswers.set(symbol, answer);
  if (scenario.silentToday?.includes(symbol)) return "no_trade";
  return answer >= (scenario.priceAtAnswer ?? Infinity) ? "live" : status;
}

function liveFor(symbol: string) {
  const { live, session_state, notesToday } = scenario;
  if (!live || session_state.state === "idle") return null;
  return liveOf(symbol, session_state, { ...live, status: liveStatus(symbol, live), notes: notesToday?.[symbol] });
}

/** O provento que entrou hoje não entrou também ontem. */
function withNotesOfToday(movement: AssetMovement): AssetMovement {
  if (!scenario.notesToday?.[movement.symbol]) return movement;
  return { ...movement, days: movement.days.map((day, index, days) => (index === days.length - 1 ? { ...day, notes: [] } : day)) };
}

/** Símbolo que o app não conhece: a rota responde 404. */
const isUnknown = (symbol: string) => symbol.startsWith("ZZZZ");

export const movementHandlers: HttpHandler[] = [
  http.get("/api/v1/market/assets/:symbol/movement", ({ params }) => {
    const symbol = String(params.symbol).toUpperCase();
    movementRequests.asset.push(symbol);
    if (failing.asset) return problem(500, "internal", "falha");
    if (isUnknown(symbol)) return problem(404, "not_found", "nao encontrado");
    return HttpResponse.json(withNotesOfToday(movementOf(symbol, scenario.session_state, liveFor(symbol))));
  }),
  http.get("/api/v1/market/assets/:symbol/movement/news", ({ params, request }) => {
    const symbol = String(params.symbol).toUpperCase();
    const query = new URL(request.url).searchParams;
    movementRequests.news.push(`${symbol}?${query.toString()}`);
    if (failing.news) return problem(500, "internal", "falha");
    // Tipo sem leitura não tem notícias aqui: a tela não pede.
    if (coverageOf(symbol) !== "covered") return problem(404, "not_found", "nao encontrado");
    const session = query.get("session") ?? LAST_SESSION;
    const scope = (query.get("scope") ?? "asset") as NewsScope;
    const window = (query.get("window") ?? "near") as NewsWindow;
    return HttpResponse.json(fakeMovementNews({ symbol, session, scope, window }, scenario.news ?? "ready"));
  }),
  http.get("/api/v1/market/movements", ({ request }) => {
    const wanted = new URL(request.url).searchParams.get("session");
    movementRequests.market.push(wanted);
    if (failing.market) return problem(500, "internal", "falha");
    const { session_state } = scenario;
    if (wanted !== null && (!isSession(wanted) || !sessionsUntil(options().last).includes(wanted))) return problem(422, "validation_failed", "Pregão fora dos 60 últimos.");
    return HttpResponse.json(marketMovements(session_state, wanted ?? session_state.last_session, options()));
  }),
  http.get("/api/v1/portfolio/movement", () => {
    if (failing.portfolio) return problem(500, "internal", "falha");
    return HttpResponse.json(portfolioMovement(scenario.session_state, options()));
  }),
];

/** O nome e o tipo de um papel de recheio, para a página dele abrir na demonstração. */
export function fillerIdentity(symbol: string) {
  const paper = paperOf(symbol);
  return { symbol, kind: paper.kind, name: paper.name, sector: paper.sector?.name ?? null, price: paper.price, volume: paper.volume };
}
