import type { Follow } from "../api/marketTypes";
import type { DayReference } from "../api/panelTypes";
import { dayOfInstant } from "../lib/dates";
import { QUOTES_AT, type StoredAsset } from "./fixtures";
import { getDb } from "./handlers";
import { followsView } from "./marketHandlers";
import { panelState } from "./panelHandlers";
import { getScopeState } from "./scope";

/*
 * De que dia são os preços do banco falso. No servidor, a cotação, o fechamento
 * anterior e o relógio do pregão andam juntos; aqui o teste e a demonstração
 * escolhem o dia da cotação, e o fechamento anterior o acompanha.
 */

const DAY_MS = 86_400_000;

/** O dia útil antes de `day`, sem olhar feriado: basta para o banco falso. */
export function weekdayBefore(day: string): string {
  let time = Date.parse(`${day}T12:00:00Z`) - DAY_MS;
  while ([0, 6].includes(new Date(time).getUTCDay())) time -= DAY_MS;
  return new Date(time).toISOString().slice(0, 10);
}

/** Uma hora de pregão (14h30 em Brasília) do dia pedido. */
const tradedAt = (day: string) => `${day}T17:30:00Z`;

/** Os ativos de todas as carteiras do banco falso. */
const allAssets = () => getScopeState().portfolios.flatMap(({ id }) => getDb(id).assets);

/** Os papéis de outro dia, pelo código. */
type OtherDays = Readonly<Record<string, string>>;

/** A cotação de um ativo no dia pedido; o Tesouro sai um dia depois. */
function quoteAt(asset: StoredAsset, day: string, others: OtherDays): string {
  const own = asset.symbol === null ? undefined : others[asset.symbol];
  return tradedAt(own ?? (asset.treasury ? weekdayBefore(day) : day));
}

/** O fechamento anterior de um ativo é o do dia útil antes da cotação dele, como o servidor mede. */
export function datedReferences(references: readonly DayReference[]): DayReference[] {
  const quotedAt = new Map(allAssets().map((asset) => [asset.id, asset.quote_at ?? QUOTES_AT]));
  return references.map((reference) => ({ ...reference, date: weekdayBefore(dayOfInstant(quotedAt.get(reference.asset_id) ?? QUOTES_AT)) }));
}

/** Põe as cotações das carteiras falsas num dia, com os fechamentos de antes delas. */
export function quotePortfolioOn(day: string, others: OtherDays = {}): void {
  for (const asset of allAssets()) if (asset.quote_price !== null) asset.quote_at = quoteAt(asset, day, others);
  panelState.references = { assets: datedReferences(panelState.references.assets) };
}

/** A resposta de `GET /market/follows` com os preços num dia. */
export function followsOn(day: string, others: OtherDays = {}): { computed_at: string; follows: Follow[] } {
  const view = followsView();
  const follows = view.follows.map((follow): Follow => {
    if (follow.asset === null) return follow;
    const own = others[follow.symbol] ?? day;
    return { ...follow, asset: { ...follow.asset, now: { ...follow.asset.now, as_of: tradedAt(own), previous_date: weekdayBefore(own) } } };
  });
  return { ...view, follows };
}
