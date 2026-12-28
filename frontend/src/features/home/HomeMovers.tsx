import { useMemo } from "react";
import { useFollows } from "../../api/market";
import { MOVERS_MIN_VOLUME, MOVERS_SHOWN, useMarketMovers } from "../../api/movement";
import type { Asset } from "../../api/types";
import { useIsAllScope } from "../../app/portfolioScope";
import { InfoTip } from "../../components/InfoTip";
import { MOVEMENTS_HREF } from "../movement/movementLinks";
import { dayMoment, dayNoteCount, dayNotes, momentText, ownHoursText, staleText } from "../portfolio/dayMoment";
import { closingText, DAY_DIGITS, FOLLOWS_ALL_HELD, MARKET_UNREAD, marketRule, NO_BASE_TEXT, NO_FOLLOWS_MOVERS, NO_QUOTE_TEXT } from "./homeStory";
import { FOLLOWS_SHOWN, followsReading, marketRanking, OWN_SHOWN } from "./movers";
import { MoverColumns, MoversBlock } from "./MoversBlock";
import { PartError } from "./PartError";
import { PartLink } from "./PartLink";
import type { HomeDay, SessionClock } from "./useHomeDay";

export const MOVERS_ID = "altas-e-baixas";

const MOVERS_INFO =
  "Quanto o preço andou contra o fechamento do pregão anterior. Na carteira e nos seguidos, com o preço ao vivo, no dia da cotação mais nova; na bolsa, no último pregão fechado, porque a B3 publica o dia inteiro só à noite. É um retrato do dia, não um sinal de compra ou venda.";

const SCREENER_HREF = "#/mercado/rastreador";

type OwnMoversProps = { day: HomeDay; index: number };

/**
 * Quantas linhas guardar para a carteira antes de o dia chegar: metade dos
 * cotados de cada lado, até cinco. Guardar sempre cinco deixaria um vão embaixo
 * de quem tem poucos ativos.
 */
const ownRows = (quoted: number) => Math.min(OWN_SHOWN, Math.ceil(quoted / 2));

/** As pontas da carteira (em "Todas", da soma), com o preço ao vivo. */
function OwnMovers({ day, index }: Readonly<OwnMoversProps>) {
  const all = useIsAllScope();
  let body = <MoverColumns ranking={day.ranking} />;
  if (day.isError) body = <PartError what="as altas e baixas" onRetry={day.retry} />;
  else if (day.quoted === 0) body = <p className="home-block__text">{NO_QUOTE_TEXT}</p>;
  else if (day.total === null) body = <p className="home-block__text">{NO_BASE_TEXT}</p>;
  return (
    <MoversBlock
      title={all ? "Nas suas carteiras" : "Na sua carteira"}
      moment={day.moment && momentText(day.moment)}
      rows={ownRows(day.quoted)}
      index={index}
      className="home-block--own"
      isPending={day.isPending}
      notes={day.moment === null ? [] : dayNotes(day.movers, day.stale, day.moment, DAY_DIGITS)}
      waitingNotes={dayNoteCount(day.expected)}
      footer={<PartLink href="#/carteira">Ver na Carteira</PartLink>}
    >
      {body}
    </MoversBlock>
  );
}

type FollowMoversProps = { assets: readonly Asset[]; clock: SessionClock; index: number };

/** As pontas do que a pessoa segue e não tem, no dia dos preços deles: a carteira pode já ter um preço de hoje e eles, não. */
function FollowMovers({ assets, clock, index }: Readonly<FollowMoversProps>) {
  const query = useFollows();
  const follows = query.data?.follows;
  const reading = useMemo(() => followsReading(follows ?? [], assets), [follows, assets]);
  const isPending = query.isPending || clock.isPending;
  const moment = isPending || reading.day === null ? null : dayMoment(clock.state, { day: reading.day, ownHours: false });
  const stale = isPending ? null : staleText(reading.stale, moment);
  let body = <MoverColumns ranking={reading.ranking} />;
  if (follows === undefined) body = <PartError what="as altas e baixas dos seguidos" onRetry={() => void query.refetch()} />;
  else if (follows.length === 0) {
    body = (
      <p className="home-block__text">
        {NO_FOLLOWS_MOVERS} <PartLink href={SCREENER_HREF}>Abrir o Rastreador</PartLink>
      </p>
    );
  } else if (reading.count === 0) body = <p className="home-block__text">{FOLLOWS_ALL_HELD}</p>;
  return (
    <MoversBlock
      title="Dos que você segue"
      moment={moment && momentText(moment)}
      rows={FOLLOWS_SHOWN}
      index={index}
      isPending={isPending}
      notes={stale === null ? [] : [stale]}
      footer={<PartLink href="#/mercado/seguidos">Ver os seguidos</PartLink>}
    >
      {body}
    </MoversBlock>
  );
}

/** As pontas da bolsa no último pregão fechado: a data vem sempre escrita. */
function MarketMoversBlock({ index }: Readonly<{ index: number }>) {
  const query = useMarketMovers();
  const { data } = query;
  const ranking = useMemo(() => marketRanking(data ?? { up: [], down: [] }), [data]);
  let body = <MoverColumns ranking={ranking} />;
  let moment: string | null = null;
  if (data?.session) moment = closingText(data.session, data.session_state.today);
  else if (!query.isPending) moment = "Último pregão fechado";
  if (data === undefined) body = <PartError what="as altas e baixas da bolsa" onRetry={() => void query.refetch()} />;
  else if (data.session === null) body = <p className="home-block__text">{MARKET_UNREAD}</p>;
  return (
    <MoversBlock
      title="Na bolsa"
      moment={moment}
      rows={MOVERS_SHOWN}
      index={index}
      isPending={query.isPending}
      notes={[marketRule(data?.min_normal_volume ?? MOVERS_MIN_VOLUME)]}
      footer={<PartLink href={MOVEMENTS_HREF}>Ver em Movimentos</PartLink>}
    >
      {body}
    </MoversBlock>
  );
}

type HomeMoversProps = {
  assets: readonly Asset[];
  day: HomeDay;
  clock: SessionClock;
  /** Sem nenhum ativo, o bloco da carteira não existe: o convite está no alto. */
  withOwn: boolean;
};

/**
 * "Altas e baixas": a carteira, os seguidos e a bolsa, sempre abertos. Cada um
 * leva na segunda linha de quando são os números: ao vivo e pregão fechado não
 * se comparam sem a data.
 */
export function HomeMovers({ assets, day, clock, withOwn }: Readonly<HomeMoversProps>) {
  const ownHours = day.moment && ownHoursText(day.moment, day.movers);
  return (
    <section id={MOVERS_ID} tabIndex={-1} className="home-section jump-target" aria-labelledby="home-movers-title">
      <div className="home-section__head">
        <h2 id="home-movers-title" className="section-title">
          Altas e baixas
        </h2>
        <InfoTip label="Sobre as altas e baixas" align="start" placement="bottom">
          {MOVERS_INFO}
          {ownHours && ` ${ownHours}`}
        </InfoTip>
      </div>
      <div className={withOwn ? "home-movers home-movers--own" : "home-movers"}>
        {withOwn && <OwnMovers day={day} index={1} />}
        <FollowMovers assets={assets} clock={clock} index={2} />
        <MarketMoversBlock index={3} />
      </div>
    </section>
  );
}
