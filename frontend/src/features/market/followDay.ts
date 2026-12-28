import type { Follow, MarketAsset } from "../../api/marketTypes";
import type { SessionState } from "../../api/movementTypes";
import { dayOfInstant, isoDay } from "../../lib/dates";
import { newestDay } from "../../lib/panel";

/*
 * De que dia são os preços dos seguidos: a regra é uma só, para o bloco do
 * Início e para Mercado › Seguidos darem a mesma resposta sobre o mesmo papel.
 * `source` não diz o dia: o servidor devolve `live` também para a cotação do
 * último pregão.
 */

/** O dia do preço de um seguido; `null` no papel que a leitura do mercado não conhece. */
const priceDayOf = ({ asset }: Follow) => (asset === null ? null : dayOfInstant(asset.now.as_of));

export type FollowsDay = {
  /** O dia mostrado: o mais novo entre os preços deles. `null` sem preço nenhum. */
  day: string | null;
  /** Os que têm preço desse dia: só estes se comparam e se contam. */
  dated: Follow[];
  /** Os que não têm, pelo código: a variação deles é a de outro dia. */
  stale: string[];
};

/** O dia do preço mais novo entre os seguidos, e quem tem e quem não tem preço dele. */
export function followsDay(follows: readonly Follow[]): FollowsDay {
  const day = newestDay(follows.map(priceDayOf));
  const isDated = (follow: Follow) => day !== null && priceDayOf(follow) === day;
  return { day, dated: follows.filter(isDated), stale: follows.filter((follow) => !isDated(follow)).map(({ symbol }) => symbol) };
}

/**
 * O rótulo do preço na tabela. "Ao vivo" só com o pregão aberto e o preço de
 * hoje; sem o relógio do servidor, não dá para saber se o dia fechou.
 */
export function priceLabel({ now }: Pick<MarketAsset, "now">, clock: SessionState | undefined): string {
  const day = dayOfInstant(now.as_of);
  if (clock === undefined) return `preço de ${isoDay(day)}`;
  return clock.state === "open" && day === clock.today ? "ao vivo" : `fech. ${isoDay(day)}`;
}
