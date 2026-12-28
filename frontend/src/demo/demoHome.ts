import { delay, http, HttpResponse, type HttpHandler } from "msw";
import type { DayReferences } from "../api/panelTypes";
import { dayOfInstant } from "../lib/dates";
import { emptyGoals, getDb } from "../test/handlers";
import { followedNow, followSymbols, unfollowSymbols } from "../test/marketHandlers";
import { sampleBenchmarkList } from "../test/benchmarkHandlers";
import { currentMarket, currentScenario } from "../test/movementHandlers";
import { marketMovers } from "../test/moversHandlers";
import { defaultObjectivesResponse } from "../test/objectivesHandlers";
import { panelState } from "../test/panelHandlers";
import { datedReferences, followsOn, quotePortfolioOn, weekdayBefore } from "../test/quoteDays";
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
  "cotacoes-de-antes",
  "papel-parado",
  "sem-variacao",
  "bloco-caido",
  "carteira-vazia",
  "sem-cotacao",
  "so-cripto",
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
  once("so-cripto", () => {
    db.assets = db.assets.filter((asset) => asset.asset_class === "crypto" && !asset.listed_on_b3);
  });
  once("sem-metas", () => {
    db.goals = emptyGoals();
  });
  datePortfolio();
  return undefined;
}

/**
 * O pregão de que são os preços, no momento pedido: o de hoje com ele aberto ou
 * à espera do arquivo, e o último fora disso. Em "cotacoes-de-antes" o pregão
 * abriu e o primeiro preço ainda não chegou.
 */
function quotedSession(): string {
  const { live, session_state } = currentScenario();
  const { state, today, last_session } = session_state;
  if (state === "idle" || has("cotacoes-de-antes")) return last_session ?? weekdayBefore(today);
  return live?.as_of ? dayOfInstant(live.as_of) : today;
}

/** O ativo da carteira que não teve negócio no dia, em "papel-parado". */
const STOPPED = "KNRI11";

/** As cotações da carteira acompanham o momento do pregão; cripto negocia também no dia em que a bolsa não abre. */
export function datePortfolio(): void {
  // A carteira é pedida antes dos movimentos: o momento do endereço vale já para ela.
  syncMovementScenario(window.location.hash);
  const day = quotedSession();
  const others: Record<string, string> = { BTC: currentMarket().session_state.today };
  if (has("papel-parado")) others[STOPPED] = weekdayBefore(day);
  quotePortfolioOn(day, others);
}

const HELD = ["ITSA4", "KNRI11"];

/** O seguido que não negocia há dias: a tela o nomeia, fora do ranking. */
const STALE = "HOLD4";

/** Os seguidos, com os preços no dia do pregão da demonstração. */
function followsNow(): ReturnType<typeof followsOn> {
  const day = quotedSession();
  return followsOn(day, { [STALE]: weekdayBefore(weekdayBefore(day)) });
}

function changeFollows(): Response {
  once("sem-seguidos", () => unfollowSymbols(followedNow()));
  once("segue-so-o-que-tem", () => {
    unfollowSymbols(followedNow());
    followSymbols(HELD);
  });
  return changedFollows();
}

/** Os seguidos sem a variação do dia ou, em "bloco-caido", com a hora do preço num formato que a tela não lê. */
function changedFollows(): Response {
  const view = followsNow();
  if (!has("sem-variacao") && !has("bloco-caido")) return HttpResponse.json(view);
  const broken = has("bloco-caido") ? { as_of: [2026, 357, 17, 30] } : {};
  const follows = view.follows.map(({ asset, ...follow }) => ({
    ...follow,
    asset: asset && { ...asset, now: { ...asset.now, previous_close: null, previous_date: null, day_change: null, ...broken } },
  }));
  return HttpResponse.json({ ...view, follows });
}

/** Quanto cada um andou no dia da demonstração. */
const DAY_FACTORS = [1.031, 0.9806, 1.0092, 0.9942, 1.0217];

/** O fechamento contra o qual o dia de cada um se mede: o de antes da cotação dele. */
function dayReferences(): DayReferences {
  datePortfolio();
  if (has("sem-variacao")) return { assets: [] };
  const known = new Set(panelState.references.assets.map((reference) => reference.asset_id));
  // Os outros cotados da carteira falsa também têm fechamento anterior: a lista das pontas fica cheia.
  const others = getDb().assets.filter((asset) => !known.has(asset.id) && asset.symbol !== null && asset.manual_price === null && asset.quote_price);
  const extra = others.map((asset, index) => ({
    asset_id: asset.id,
    date: "",
    previous_close: (asset.quote_price ?? 0) / (DAY_FACTORS[index % DAY_FACTORS.length] ?? 1),
    previous_quantity: asset.quantity,
    bought: 0,
    sold: 0,
  }));
  return { assets: datedReferences([...panelState.references.assets, ...extra]) };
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
  route("/api/v1/market/movers", 1200, "erro-bolsa", () => (has("sem-variacao") ? HttpResponse.json({ ...marketMovers(), up: [], down: [] }) : undefined)),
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
