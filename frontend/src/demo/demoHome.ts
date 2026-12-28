import { delay, http, HttpResponse, type HttpHandler } from "msw";
import type { DayReferences } from "../api/panelTypes";
import { emptyGoals, getDb } from "../test/handlers";
import { followedNow, followsView, followSymbols, unfollowSymbols } from "../test/marketHandlers";
import { sampleBenchmarkList } from "../test/benchmarkHandlers";
import { currentMarket } from "../test/movementHandlers";
import { defaultObjectivesResponse } from "../test/objectivesHandlers";
import { panelState } from "../test/panelHandlers";
import { syncMovementScenario } from "./demoMovement";

/*
 * Os estados do Início na demonstração (docs/design.md, "Início › Estados"),
 * pelo endereço: `#/inicio?inicio=sem-metas`. Cabem vários de uma vez, com
 * vírgula: `?inicio=sem-seguidos,erro-bolsa`. Os momentos do pregão são os de
 * sempre, em `?movimento=` (demoMovement.ts). Tudo FICTÍCIO.
 */
export const HOME_STATES = [
  "carregando",
  "devagar",
  "precos-andando",
  "carteira-vazia",
  "sem-cotacao",
  "sem-metas",
  "sem-seguidos",
  "segue-so-o-que-tem",
  "sem-objetivos",
  "sem-noticias",
  "buscando-noticias",
  "erro-dia",
  "erro-mes",
  "erro-seguidos",
  "erro-bolsa",
  "erro-objetivos",
  "erro-indices",
  "erro-noticias-holdings",
  "erro-noticias-follows",
  "erro-noticias-market",
] as const;
export type HomeState = (typeof HOME_STATES)[number];

/** Os estados pedidos no endereço (`?inicio=` depois da rota). */
export function homeStatesOf(hash: string): ReadonlySet<HomeState> {
  const at = hash.indexOf("?");
  const wanted = at === -1 ? [] : (new URLSearchParams(hash.slice(at)).get("inicio") ?? "").split(",");
  return new Set(HOME_STATES.filter((name) => wanted.includes(name)));
}

const has = (name: HomeState) => homeStatesOf(window.location.hash).has(name);

const failed = () => HttpResponse.json({ code: "internal", title: "", detail: "falha da demonstração", status: 500 }, { status: 500 });

/** A espera pedida: "carregando" não volta, "devagar" volta depois de `ms`. */
async function wait(ms: number): Promise<void> {
  // O momento do pregão (`?movimento=`) vale também para quem é pedido antes dos movimentos.
  syncMovementScenario(window.location.hash);
  if (has("carregando")) await delay("infinite");
  if (has("devagar")) await delay(ms);
}

/** Uma rota que falha num estado e, fora dele, segue para o banco falso. */
const route = (path: string, ms: number, error: HomeState, instead?: () => Response | undefined): HttpHandler =>
  http.get(path, async () => {
    await wait(ms);
    return has(error) ? failed() : instead?.();
  });

/** O que muda na carteira falsa, uma vez só: depois disso ela é a da pessoa, e o primeiro ativo fica. */
const applied = new Set<HomeState>();
function once(name: HomeState, change: () => void): void {
  if (!has(name) || applied.has(name)) return;
  applied.add(name);
  change();
}

function changePortfolio(): undefined {
  const db = getDb();
  once("carteira-vazia", () => {
    db.assets = [];
  });
  once("sem-cotacao", () => {
    db.assets = db.assets.filter((asset) => asset.symbol === null);
  });
  once("sem-metas", () => {
    db.goals = emptyGoals();
  });
  return undefined;
}

const HELD = ["ITSA4", "KNRI11"];

/** O papel que segue sem preço de hoje com o pregão aberto: a tela o nomeia, fora do ranking. */
const STALE = "HOLD4";

/** Os seguidos, com o preço ao vivo enquanto o pregão da demonstração está aberto. */
function followsNow(): Response {
  const view = followsView();
  if (currentMarket().session_state.state !== "open") return HttpResponse.json(view);
  const follows = view.follows.map((follow) => {
    if (follow.asset === null || follow.symbol === STALE) return follow;
    return { ...follow, asset: { ...follow.asset, now: { ...follow.asset.now, source: "live" as const } } };
  });
  return HttpResponse.json({ ...view, follows });
}

function changeFollows(): Response {
  once("sem-seguidos", () => unfollowSymbols(followedNow()));
  once("segue-so-o-que-tem", () => {
    unfollowSymbols(followedNow());
    followSymbols(HELD);
  });
  return followsNow();
}

const DAY_MS = 86_400_000;

/** O dia útil antes de um pregão, sem olhar feriado: basta para a demonstração. */
function dayBefore(session: string): string {
  let day = Date.parse(`${session}T12:00:00Z`) - DAY_MS;
  while ([0, 6].includes(new Date(day).getUTCDay())) day -= DAY_MS;
  return new Date(day).toISOString().slice(0, 10);
}

/** Quanto cada um andou no dia da demonstração. */
const DAY_FACTORS = [1.031, 0.9806, 1.0092, 0.9942, 1.0217];

/** O fechamento contra o qual o dia se mede, no calendário do pregão da demonstração. */
function dayReferences(): DayReferences {
  const { today, last_session, state } = currentMarket().session_state;
  const measured = state === "idle" ? (last_session ?? today) : today;
  const date = dayBefore(measured);
  const known = new Set(panelState.references.assets.map((reference) => reference.asset_id));
  // Os outros cotados da carteira falsa também têm fechamento anterior: a lista das pontas fica cheia.
  const others = getDb().assets.filter((asset) => !known.has(asset.id) && asset.symbol !== null && asset.manual_price === null && asset.quote_price);
  const extra = others.map((asset, index) => ({
    asset_id: asset.id,
    previous_close: (asset.quote_price ?? 0) / (DAY_FACTORS[index % DAY_FACTORS.length] ?? 1),
    previous_quantity: asset.quantity,
    bought: 0,
    sold: 0,
  }));
  return { assets: [...panelState.references.assets, ...extra].map((reference) => ({ ...reference, date })) };
}

const noNews = (updated: string | null) =>
  HttpResponse.json({ updated, days: 30, total: 0, by_symbol: [], items: [], uncovered: [] });

function newsInstead(): Response | undefined {
  if (has("buscando-noticias")) return noNews(null);
  return has("sem-noticias") ? noNews(new Date().toISOString()) : undefined;
}

export const demoHomeHandlers: HttpHandler[] = [
  http.get("/api/v1/portfolio", () => changePortfolio()),
  route("/api/v1/portfolio/day-reference", 900, "erro-dia", () => HttpResponse.json(dayReferences())),
  route("/api/v1/portfolio/month", 1400, "erro-mes"),
  route("/api/v1/market/follows", 1800, "erro-seguidos", changeFollows),
  route("/api/v1/market/movers", 1200, "erro-bolsa"),
  route("/api/v1/objectives", 2000, "erro-objetivos", () =>
    has("sem-objetivos") ? HttpResponse.json({ ...defaultObjectivesResponse, objectives: [] }) : undefined,
  ),
  route("/api/v1/benchmark-objectives", 1600, "erro-indices", () => (has("sem-objetivos") ? HttpResponse.json(sampleBenchmarkList([])) : undefined)),
  http.get("/api/v1/news", async ({ request }) => {
    const list = new URL(request.url).searchParams.get("list") ?? "holdings";
    await wait(list === "holdings" ? 2600 : 2200);
    return has(`erro-noticias-${list}` as HomeState) ? failed() : newsInstead();
  }),
];

/** Quanto cada papel anda por vez no estado "precos-andando": o bastante para a ordem mudar. */
const STEPS = [1.013, 0.991, 1.009, 0.985, 1.017];

/** Anda os preços da carteira falsa um passo; `false` quando o estado não foi pedido. */
export function walkPrices(step: number): boolean {
  if (!has("precos-andando")) return false;
  getDb().assets.forEach((asset, index) => {
    if (asset.quote_price !== null && asset.symbol !== null) asset.quote_price *= STEPS[(index + step) % STEPS.length] ?? 1;
  });
  return true;
}
