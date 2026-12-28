import type { Criteria, Follow, MarketAsset, Universe } from "../../api/marketTypes";
import type { SessionState } from "../../api/movementTypes";
import { isoDay } from "../../lib/dates";
import { formatSignedPercent, joinNames, plural } from "../../lib/format";
import type { Money } from "../../lib/money";
import { direction } from "../../lib/story";
import { dayMoment, isLive, ofShownDay, onMoment, type DayMoment } from "../portfolio/dayMoment";
import { followsDay } from "./followDay";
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

/** Os verbos do dia, um e vários: no presente com o pregão aberto, no passado fora dele. */
type DayVerbs = { up: [string, string]; down: [string, string]; flat: [string, string] };
const LIVE_VERBS: DayVerbs = { up: ["sobe", "sobem"], down: ["cai", "caem"], flat: ["está estável", "estão estáveis"] };
const PAST_VERBS: DayVerbs = { up: ["subiu", "subiram"], down: ["caiu", "caíram"], flat: ["ficou estável", "ficaram estáveis"] };

/** "7 sobem, 4 caem e 1 está estável hoje"; a parte vazia sai, e sem nenhuma não há frase. */
function movesText(changes: readonly number[], moment: DayMoment): string {
  const verbs = isLive(moment) ? LIVE_VERBS : PAST_VERBS;
  const count = (wanted: keyof DayVerbs) => changes.filter((change) => direction(change * 100, 0.005) === wanted).length;
  const parts = (["up", "down", "flat"] as const).flatMap((wanted) => {
    const total = count(wanted);
    return total === 0 ? [] : [`${total} ${plural(total, verbs[wanted])}`];
  });
  return parts.length === 0 ? "" : `${joinNames(parts)} ${onMoment(moment)}`;
}

/** Até quantos papéis a frase nomeia; daí em diante, só quantos são. */
const NAMED = 3;

/** "Sem preço de hoje: HOLD4."; `aside` vai depois da contagem, quando são muitos para nomear. */
function missingText(what: string, symbols: readonly string[], aside = ""): string[] {
  if (symbols.length === 0) return [];
  const who = symbols.length > NAMED ? `${symbols.length} ativos${aside}` : joinNames(symbols);
  return [`${what}: ${who}.`];
}

/**
 * "Você segue 12 ativos: 7 sobem e 4 caem hoje. Sem preço de hoje: HOLD4." Conta
 * só quem tem preço do dia mais novo e nomeia os outros: os que se mexeram, os
 * estáveis e os nomeados dão o total do começo da frase.
 */
export function followsSummary(follows: readonly Follow[], clock: SessionState | undefined): string {
  const count = follows.length;
  if (count === 0) return "Você ainda não segue nenhum ativo. Siga pela busca, pelo rastreador ou pela página de um ativo.";
  const head = `Você segue ${count} ${plural(count, ["ativo", "ativos"])}`;
  const { day, dated, stale } = followsDay(follows);
  const moment = dayMoment(clock, day === null ? null : { day, ownHours: false });
  if (moment === null) return `${head}. Nenhum tem preço agora.`;
  const measured = dated.flatMap(({ asset }) => asset?.now.day_change ?? []);
  const unmeasured = dated.filter(({ asset }) => asset?.now.day_change == null).map(({ symbol }) => symbol);
  const moves = movesText(measured, moment);
  return [
    moves === "" ? `${head}.` : `${head}: ${moves}.`,
    ...missingText(`Sem preço ${ofShownDay(moment)}`, stale, "; a tabela diz o dia de cada um"),
    ...missingText("Sem fechamento anterior", unmeasured),
  ].join(" ");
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
