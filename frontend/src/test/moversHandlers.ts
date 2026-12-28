import { http, HttpResponse, type HttpHandler } from "msw";
import type { MarketMover, MarketMovers, MovementRow } from "../api/movementTypes";
import { marketSymbolState } from "./marketHandlers";
import { currentMarket } from "./movementHandlers";
import { unknownField, validationProblem } from "./sortQuery";

/*
 * `GET /market/movers` no banco falso (docs/api.md § Movimentos): as pontas do
 * pregão de `test/movementMarket.ts`, só com papel de volume normal acima do
 * corte. Papéis e números inventados.
 */

let failing = false;

/** Faz falhar a leitura (500, até `resetMovers`). */
export function failMovers() {
  failing = true;
}

export function resetMovers() {
  failing = false;
}

function moverOf({ symbol, name, kind, change_percent, normal_volume, in_portfolio }: MovementRow): MarketMover {
  const known = marketSymbolState(symbol);
  return {
    symbol,
    name,
    kind,
    change_percent: change_percent ?? 0,
    normal_volume: normal_volume ?? 0,
    in_portfolio: in_portfolio || known.held,
    followed: known.followed,
  };
}

/** As `limit` maiores altas e baixas entre os papéis do corte; empate pelo código. */
export function marketMovers(limit = 3, minNormalVolume = 1_000_000): MarketMovers {
  const { session, session_state, rows } = currentMarket();
  const liquid = rows.filter((row) => (row.normal_volume ?? 0) >= minNormalVolume).map(moverOf);
  const byCode = (a: MarketMover, b: MarketMover) => a.symbol.localeCompare(b.symbol);
  const up = liquid.filter((row) => row.change_percent > 0).sort((a, b) => b.change_percent - a.change_percent || byCode(a, b));
  const down = liquid.filter((row) => row.change_percent < 0).sort((a, b) => a.change_percent - b.change_percent || byCode(a, b));
  return { session, session_state, min_normal_volume: minNormalVolume, papers: liquid.length, up: up.slice(0, limit), down: down.slice(0, limit) };
}

export const moversHandlers: HttpHandler[] = [
  http.get("/api/v1/market/movers", ({ request }) => {
    if (failing) return HttpResponse.json({ code: "internal", title: "", detail: "falha", status: 500 }, { status: 500 });
    const { searchParams } = new URL(request.url);
    const unknown = unknownField(searchParams, ["limit", "min_normal_volume"]);
    if (unknown !== null) return validationProblem(unknown);
    const limit = Number(searchParams.get("limit") ?? 3);
    if (!(limit >= 1 && limit <= 10)) return validationProblem("limit vai de 1 a 10");
    return HttpResponse.json(marketMovers(limit, Number(searchParams.get("min_normal_volume") ?? 1_000_000)));
  }),
];
