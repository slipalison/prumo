import type { Criteria, Follow, MarketAsset, Universe } from "../../api/marketTypes";
import { isoDay } from "../../lib/dates";
import { formatSignedPercent, plural } from "../../lib/format";
import type { Money } from "../../lib/money";
import { direction } from "../../lib/story";
import { UNIVERSE_LABEL } from "./marketText";
import { returnsSentence, type ReturnsView } from "./returnsText";

/*
 * Os títulos-conclusão do mercado (docs/design.md, "Gráficos e números"):
 * fatos com número, nunca conselho. O rastreador diz quantos papéis passam
 * nos critérios da pessoa, não quais são "os melhores".
 */

/** Se a pessoa pôs algum critério (faixa, lista ou corte). */
export function hasCriteria(criteria: Criteria): boolean {
  const ranges = Object.values(criteria.ranges ?? {}).some(
    (range) => range && ((range.min !== undefined && range.min !== null) || (range.max !== undefined && range.max !== null)),
  );
  const scale = (criteria.adherence_min ?? null) !== null || (criteria.coverage_min ?? null) !== null;
  const lists = [criteria.sectors, criteria.segments, criteria.seals].some((list) => (list?.length ?? 0) > 0);
  return ranges || scale || lists || Boolean(criteria.exclude_judicial_recovery);
}

/** "361 ações negociadas nos últimos pregões" (sem critério): o gênero e o número concordam com o papel. */
function tradedTitle(universeSize: number, label: { one: string; plural: string }, fem: boolean): string {
  const one = universeSize === 1;
  const noun = one ? label.one : label.plural;
  const traded = `negociad${fem ? "a" : "o"}${one ? "" : "s"}`;
  return `${universeSize} ${noun} ${traded} nos últimos pregões`;
}

/** "32 de 361 ações passam nos seus critérios"; sem critério, "As 361 ações negociadas nos últimos pregões". */
export function screenerTitle(total: number, universeSize: number, universe: Universe, criteria: Criteria): string {
  const label = UNIVERSE_LABEL[universe];
  const fem = universe === "stocks";
  if (universeSize === 0) return `Nenhum${fem ? "a" : ""} ${label.one} na tabela ainda`;
  if (!hasCriteria(criteria)) return tradedTitle(universeSize, label, fem);
  if (total === 0) return `Nenhum${fem ? "a" : ""} d${fem ? "as" : "os"} ${universeSize} ${label.plural} passa nos seus critérios`;
  return `${total} de ${universeSize} ${label.plural} ${total === 1 ? "passa" : "passam"} nos seus critérios`;
}

/**
 * O que a tabela mede, a unidade e de quando; com o retorno no período, a
 * segunda frase é a legenda dele: a janela, o retorno de cada referência e
 * quantos papéis ficaram acima e abaixo.
 */
export function screenerSubtitle(asOf: string | null, returns?: ReturnsView): string {
  const when = asOf ? `Fechamento de ${isoDay(asOf, true)}` : "Fechamento do último pregão lido";
  const measures = `${when}; liquidez média diária dos últimos 30 pregões; DY pelos proventos que a B3 lista em 12 meses.`;
  const period = returns ? returnsSentence(returns) : "";
  return period ? `${measures} ${period}` : measures;
}

/** "Você segue 4 ativos fora da carteira: 3 subiram e 1 caiu hoje." */
export function followsSummary(follows: readonly Follow[]): string {
  const count = follows.length;
  if (count === 0) return "Você ainda não segue nenhum ativo. Siga pela busca, pelo rastreador ou pela página de um ativo.";
  const head = `Você segue ${count} ${plural(count, ["ativo", "ativos"])}`;
  const changes = follows.map((f) => f.asset?.now.day_change).filter((c): c is number => c !== null && c !== undefined);
  if (changes.length === 0) return `${head}.`;
  const up = changes.filter((c) => direction(c * 100, 0.005) === "up").length;
  const down = changes.filter((c) => direction(c * 100, 0.005) === "down").length;
  const parts: string[] = [];
  if (up > 0) parts.push(`${up} ${up === 1 ? "subiu" : "subiram"}`);
  if (down > 0) parts.push(`${down} ${down === 1 ? "caiu" : "caíram"}`);
  const flat = changes.length - up - down;
  if (flat > 0) parts.push(`${flat} ${flat === 1 ? "ficou estável" : "ficaram estáveis"}`);
  return `${head}: ${parts.join(", ").replace(/, ([^,]*)$/, " e $1")} no último pregão.`;
}

/** "FORT3 está a R$ 42,00, +5,00% sobre o fechamento de 27/11/2026." */
export function assetSummary(asset: MarketAsset, money: Money): string {
  const price = money.brl(asset.now.price);
  const base = `${asset.symbol} está a ${price}`;
  const change = asset.now.day_change;
  const previous = asset.now.previous_date ?? null;
  if (change === null) return `${base}.`;
  const reference = previous ? `o fechamento de ${isoDay(previous, true)}` : "o fechamento anterior";
  const when = asset.now.source === "close" ? ` (fechamento de ${isoDay(asset.price_date, true)})` : "";
  return `${base}${when}, ${formatSignedPercent(change * 100, 2)} sobre ${reference}.`;
}
