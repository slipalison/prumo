import { delay, http, HttpResponse, type HttpHandler } from "msw";
import type { MarketAsset } from "../api/marketTypes";
import { marketRowOf } from "../test/marketHandlers";
import { failMovement, fillerIdentity, movementBrief, MOVEMENT_SCENARIOS, resetMovement, setMovementScenario } from "../test/movementHandlers";
import { coverageOf } from "../test/movementFake";
import { failMovers, resetMovers } from "../test/moversHandlers";

/**
 * Os movimentos na demonstração. Sem nada no endereço, é a quarta, 23/12/2026,
 * antes da abertura, com o pregão calmo de 22/12. Os outros momentos pelo
 * endereço, em qualquer tela (`#/mercado/movimentos?movimento=extremo`), e ficam
 * até outro ser pedido ou a página recarregar. Papéis e números inventados.
 */
type Name = keyof typeof MOVEMENT_SCENARIOS | "carregando" | "erro";

let scenario: Name | null = null;

const isScenario = (name: string): name is keyof typeof MOVEMENT_SCENARIOS => name in MOVEMENT_SCENARIOS;

/** O momento pedido no endereço (`?movimento=…` depois da rota), se existe. */
export function movementScenarioOf(hash: string): Name | null {
  const at = hash.indexOf("?");
  const wanted = at === -1 ? null : new URLSearchParams(hash.slice(at)).get("movimento");
  if (wanted === null) return null;
  return wanted === "carregando" || wanted === "erro" || isScenario(wanted) ? wanted : null;
}

/** Troca o momento quando o endereço pede outro. Devolve se trocou. */
export function syncMovementScenario(hash: string): boolean {
  const wanted = movementScenarioOf(hash);
  if (wanted === null || wanted === scenario) return false;
  scenario = wanted;
  resetMovement();
  resetMovers();
  if (wanted === "erro") {
    failMovement({ asset: true, news: true, market: true, portfolio: true });
    failMovers();
  } else if (wanted !== "carregando") setMovementScenario(wanted);
  return true;
}

/** Confere o endereço e deixa o pedido seguir para o banco falso; em "carregando", ele não volta. */
async function follow(): Promise<undefined> {
  syncMovementScenario(window.location.hash);
  if (scenario === "carregando") await delay("infinite");
  return undefined;
}

/** Um papel que só existe na página do pregão: a página dele abre com o preço e o movimento. */
function onlyMoves(symbol: string): MarketAsset {
  const { kind, name, sector, price, volume } = fillerIdentity(symbol);
  return {
    symbol,
    kind,
    name,
    issuer: symbol.slice(0, 4),
    sector,
    subsector: null,
    segment: null,
    price,
    price_date: "2026-12-22",
    liquidity: volume,
    sessions: 60,
    values: { price, liquidity: volume },
    gaps: {},
    judicial_recovery: null,
    followed: false,
    in_portfolio: false,
    isin: `BR${symbol.slice(0, 4)}ACNOR0`,
    asset_id: null,
    computed_at: "2026-12-22T23:00:00Z",
    now: { price, source: "close", as_of: "2026-12-22T21:00:00Z", previous_close: null, previous_date: null, day_change: null },
    ...movementBrief(symbol),
  };
}

export const demoMovementHandlers: HttpHandler[] = [
  http.get("/api/v1/market/movements", follow),
  http.get("/api/v1/market/movers", follow),
  http.get("/api/v1/portfolio/movement", follow),
  http.get("/api/v1/market/assets/:symbol/movement", follow),
  http.get("/api/v1/market/assets/:symbol/movement/news", follow),
  http.get("/api/v1/market/assets/:symbol", ({ params }) => {
    syncMovementScenario(window.location.hash);
    const symbol = String(params.symbol).toUpperCase();
    const listed = /^[A-Z]{4}(3|4|5|6|11)$/.test(symbol);
    if (!listed || marketRowOf(symbol) || coverageOf(symbol) !== "covered") return undefined;
    return HttpResponse.json(onlyMoves(symbol));
  }),
];
