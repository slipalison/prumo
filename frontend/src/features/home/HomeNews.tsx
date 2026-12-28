import { useMemo, type ReactNode } from "react";
import { useFollows } from "../../api/market";
import { useFrontNews } from "../../api/news";
import { NEWS_LISTS, type NewsItem, type NewsListKey } from "../../api/newsTypes";
import type { Asset } from "../../api/types";
import { InfoTip } from "../../components/InfoTip";
import { Panel } from "../../components/Layout";
import { PartError } from "../../components/PartError";
import { staggerIndex } from "../../lib/motion";
import { NewsCard } from "../news/NewsCard";
import { NewsCardSkeleton } from "../news/NewsSkeleton";
import { NEWS_LIST_LABEL, newsKey, newsListHref, noNewsText } from "../news/newsStory";
import { symbolReader, type SymbolReader } from "../news/newsSymbols";
import { Uncovered } from "../news/Uncovered";
import { FRONT_SHOWN, type FrontSource } from "./frontNews";
import { HomePart } from "./HomePart";
import { FOLLOWS_ALL_HELD, NEWS_REPEATED, NEWS_SEARCHING, NO_FOLLOWS_NEWS } from "./homeStory";
import { followedOnly } from "./movers";
import { PartLink } from "./PartLink";
import { useSteadyFront } from "./useSteadyFront";

export const NEWS_ID = "noticias";

const NEWS_INFO =
  "Manchetes de veículos de fora, só com título, veículo, data e capa. A matéria abre no site do veículo, em outra aba. O Prumo não escreve nem escolhe as notícias, e elas não são recomendação.";

/** "Ver todas", três vezes na tela: quem ouve recebe de qual lista. */
const ALL_LABEL: Record<NewsListKey, string> = {
  holdings: "Ver todas as notícias de minhas posições",
  follows: "Ver todas as notícias dos títulos que sigo",
  market: "Ver todas as notícias do mercado em geral",
};

const COMPACT_WAITING = Array.from({ length: FRONT_SHOWN - 1 }, (_, index) => index);

function NewsWaiting({ list }: Readonly<{ list: NewsListKey }>) {
  return (
    <output className="home-news__items" aria-label={`Carregando: ${NEWS_LIST_LABEL[list]}`}>
      <NewsCardSkeleton size="feature" symbols={list !== "market"} />
      <span className="home-news__more">
        {COMPACT_WAITING.map((row) => (
          <NewsCardSkeleton key={row} size="compact" symbols={list !== "market"} />
        ))}
      </span>
    </output>
  );
}

type FrontItemsProps = { items: readonly NewsItem[]; readSymbol: SymbolReader };

/** O destaque (`pickFront` o põe em primeiro) e as outras compactas; as que passam de `FRONT_SHOWN` só aparecem onde há vão para elas. */
function FrontItems({ items, readSymbol }: Readonly<FrontItemsProps>) {
  const [first, ...rest] = items;
  if (!first) return null;
  return (
    <div className="home-news__items">
      <NewsCard item={first} size="feature" readSymbol={readSymbol} />
      {rest.length > 0 && (
        <ul className="home-news__more">
          {rest.map((item, index) => (
            <li key={newsKey(item)} className={index + 1 < FRONT_SHOWN ? undefined : "home-news__filler"}>
              <NewsCard item={item} size="compact" readSymbol={readSymbol} />
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

/** Os seguidos que podem ter notícia: nenhum, só os que já estão na carteira, ou algum. */
function useFollowsGap(list: NewsListKey, assets: readonly Asset[]): ReactNode {
  const follows = useFollows().data?.follows;
  if (list !== "follows" || follows === undefined) return null;
  if (follows.length === 0) {
    return (
      <>
        {NO_FOLLOWS_NEWS} <PartLink href="#/mercado/rastreador">Abrir o Rastreador</PartLink>
      </>
    );
  }
  return followedOnly(follows, assets).length === 0 ? FOLLOWS_ALL_HELD : null;
}

type FrontListProps = {
  list: NewsListKey;
  query: ReturnType<typeof useFrontNews>;
  /** As matérias escolhidas para esta lista; `null` enquanto ela ou uma anterior não chega. */
  picked: readonly NewsItem[] | null;
  assets: readonly Asset[];
  readSymbol: SymbolReader;
  index: number;
};

/** Uma das três listas: o nome, até quatro matérias e a lista inteira a um toque. */
function FrontList({ list, query, picked, assets, readSymbol, index }: Readonly<FrontListProps>) {
  const { data } = query;
  const gap = useFollowsGap(list, assets);
  const waiting = query.isPending || (picked === null && !query.isError);

  let empty: ReactNode = gap;
  if (empty === null && data) {
    if (data.items.length > 0) empty = NEWS_REPEATED;
    else empty = data.updated === null ? NEWS_SEARCHING : `${noNewsText(list, data.days)}.`;
  }

  let body: ReactNode = <p className="home-block__text">{empty}</p>;
  if (waiting) body = <NewsWaiting list={list} />;
  else if (data === undefined) body = <PartError what="as notícias" onRetry={() => void query.refetch()} />;
  else if (picked !== null && picked.length > 0) body = <FrontItems items={picked} readSymbol={readSymbol} />;

  return (
    <Panel title={NEWS_LIST_LABEL[list]} titleAs="h3" className="home-block m-enter" style={staggerIndex(index)}>
      <div className="home-block__body">{body}</div>
      {data && <Uncovered symbols={data.uncovered} />}
      <div className="home-block__foot">
        <PartLink href={newsListHref(list)} label={ALL_LABEL[list]}>
          Ver todas
        </PartLink>
      </div>
    </Panel>
  );
}

/** O que uma lista tem para escolher. */
function frontSource({ data, dataUpdatedAt, isError }: ReturnType<typeof useFrontNews>): FrontSource {
  if (data) return { items: data.items, readAt: dataUpdatedAt };
  return isError ? { items: [], readAt: 0 } : null;
}

/** "Notícias": as três listas com os nomes da pessoa, sempre abertas, sem repetir matéria entre elas. */
export function HomeNews({ assets, index }: Readonly<{ assets: readonly Asset[]; index: number }>) {
  const queries = [useFrontNews("holdings"), useFrontNews("follows"), useFrontNews("market")];
  const readSymbol = useMemo(() => symbolReader(assets), [assets]);
  const picks = useSteadyFront(queries.map(frontSource), NEWS_LISTS.indexOf("market"));
  return (
    <section id={NEWS_ID} tabIndex={-1} className="home-section jump-target" aria-labelledby="home-news-title">
      <div className="home-section__head">
        <h2 id="home-news-title" className="section-title">
          Notícias
        </h2>
        <InfoTip label="De onde vêm as notícias" align="start" placement="bottom">
          {NEWS_INFO}
        </InfoTip>
      </div>
      <div className="home-news">
        {NEWS_LISTS.map((list, position) => {
          const query = queries[position];
          return (
            query && (
              <HomePart key={list} what="as notícias" title={NEWS_LIST_LABEL[list]} titleAs="h3">
                <FrontList
                  list={list}
                  query={query}
                  picked={picks[position] ?? null}
                  assets={assets}
                  readSymbol={readSymbol}
                  index={index + position}
                />
              </HomePart>
            )
          );
        })}
      </div>
    </section>
  );
}
