import { useMemo } from "react";
import { useFollows } from "../../api/market";
import { MOVERS_MIN_VOLUME, MOVERS_SHOWN, useMarketMovers } from "../../api/movement";
import type { Asset } from "../../api/types";
import { useIsAllScope } from "../../app/portfolioScope";
import { ErrorBoundary } from "../../components/ErrorBoundary";
import { InfoTip } from "../../components/InfoTip";
import { PartError } from "../../components/PartError";
import { MOVEMENTS_HREF } from "../movement/movementLinks";
import { dayMoment, dayNoteCount, dayNotes, momentText, ownHoursText, staleText, unmeasuredText } from "../portfolio/dayMoment";
import { closingText, DAY_DIGITS, FOLLOWS_ALL_HELD, MARKET_UNREAD, marketRule, NO_BASE_TEXT, NO_FOLLOWS_MOVERS, NO_QUOTE_TEXT } from "./homeStory";
import { HomePart } from "./HomePart";
import { FOLLOWS_SHOWN, followsReading, marketRanking, OWN_SHOWN } from "./movers";
import { MoverColumns, MoversBlock } from "./MoversBlock";
import { PartLink } from "./PartLink";
import { useHomeDay, useSessionClock } from "./useHomeDay";

export const MOVERS_ID = "altas-e-baixas";

const MOVERS_INFO =
  "Quanto o preço andou contra o fechamento do pregão anterior. Na carteira e nos seguidos, com o preço ao vivo, no dia da cotação mais nova; na bolsa, no último pregão fechado, porque a B3 publica o dia inteiro só à noite. É um retrato do dia, não um sinal de compra ou venda.";

const SCREENER_HREF = "#/mercado/rastreador";

/**
 * Quantas linhas guardar para a carteira antes de o dia chegar: metade dos
 * cotados de cada lado, até cinco. Guardar sempre cinco deixaria um vão embaixo
 * de quem tem poucos ativos.
 */
const ownRows = (quoted: number) => Math.min(OWN_SHOWN, Math.ceil(quoted / 2));

type OwnMoversProps = { assets: Asset[]; title: string; index: number };

/** As pontas da carteira (em "Todas", da soma), com o preço ao vivo. */
function OwnMovers({ assets, title, index }: Readonly<OwnMoversProps>) {
  const day = useHomeDay(assets);
  let body = <MoverColumns ranking={day.ranking} />;
  if (day.isError) body = <PartError what="as altas e baixas" onRetry={day.retry} />;
  else if (day.quoted === 0) body = <p className="home-block__text">{NO_QUOTE_TEXT}</p>;
  else if (day.total === null) body = <p className="home-block__text">{NO_BASE_TEXT}</p>;
  return (
    <MoversBlock
      title={title}
      moment={day.moment && momentText(day.moment)}
      rows={ownRows(day.quoted)}
      index={index}
      className="home-block--own"
      isPending={day.isPending}
      notes={day.moment === null ? [] : dayNotes(day, day.moment, DAY_DIGITS)}
      waitingNotes={dayNoteCount(day.expected)}
      footer={<PartLink href="#/carteira">Ver na Carteira</PartLink>}
    >
      {body}
    </MoversBlock>
  );
}

const FOLLOWS_TITLE = "Dos que você segue";
type FollowMoversProps = { assets: readonly Asset[]; index: number };

/** As pontas do que a pessoa segue e não tem, no dia dos preços deles: a carteira pode já ter um preço de hoje e eles, não. */
function FollowMovers({ assets, index }: Readonly<FollowMoversProps>) {
  const clock = useSessionClock();
  const query = useFollows();
  const follows = query.data?.follows;
  const reading = useMemo(() => followsReading(follows ?? [], assets), [follows, assets]);
  const isPending = query.isPending || clock.isPending;
  const moment = isPending || reading.day === null ? null : dayMoment(clock.state, { day: reading.day, ownHours: false });
  const notes = isPending ? [] : [staleText(reading.stale, moment), unmeasuredText(reading.unmeasured)].filter((note) => note !== null);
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
      title={FOLLOWS_TITLE}
      moment={moment && momentText(moment)}
      rows={FOLLOWS_SHOWN}
      index={index}
      isPending={isPending}
      notes={notes}
      footer={<PartLink href="#/mercado/seguidos">Ver os seguidos</PartLink>}
    >
      {body}
    </MoversBlock>
  );
}

const MARKET_TITLE = "Na bolsa";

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
      title={MARKET_TITLE}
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

/** O ⓘ do assunto; `more` diz por que alguém da carteira pode ficar fora das listas. */
function MoversTip({ more }: Readonly<{ more: string | null }>) {
  return (
    <InfoTip label="Sobre as altas e baixas" align="start" placement="bottom">
      {MOVERS_INFO}
      {more && ` ${more}`}
    </InfoTip>
  );
}

function OwnMoversTip({ assets }: Readonly<{ assets: Asset[] }>) {
  const { moment, movers } = useHomeDay(assets);
  return <MoversTip more={moment && ownHoursText(moment, movers)} />;
}

type HomeMoversProps = {
  assets: Asset[];
  /** Sem nenhum ativo, o bloco da carteira não existe: o convite está no alto. */
  withOwn: boolean;
};

/**
 * "Altas e baixas": a carteira, os seguidos e a bolsa, sempre abertos. Cada um
 * leva na segunda linha de quando são os números: ao vivo e pregão fechado não
 * se comparam sem a data.
 */
export function HomeMovers({ assets, withOwn }: Readonly<HomeMoversProps>) {
  const ownTitle = useIsAllScope() ? "Nas suas carteiras" : "Na sua carteira";
  return (
    <section id={MOVERS_ID} tabIndex={-1} className="home-section jump-target" aria-labelledby="home-movers-title">
      <div className="home-section__head">
        <h2 id="home-movers-title" className="section-title">
          Altas e baixas
        </h2>
        <ErrorBoundary renderFallback={() => <MoversTip more={null} />}>
          <OwnMoversTip assets={assets} />
        </ErrorBoundary>
      </div>
      <div className={withOwn ? "home-movers home-movers--own" : "home-movers"}>
        {withOwn && (
          <HomePart what="as altas e baixas" title={ownTitle} titleAs="h3" className="home-block--own">
            <OwnMovers assets={assets} title={ownTitle} index={1} />
          </HomePart>
        )}
        <HomePart what="as altas e baixas dos seguidos" title={FOLLOWS_TITLE} titleAs="h3">
          <FollowMovers assets={assets} index={2} />
        </HomePart>
        <HomePart what="as altas e baixas da bolsa" title={MARKET_TITLE} titleAs="h3">
          <MarketMoversBlock index={3} />
        </HomePart>
      </div>
    </section>
  );
}
