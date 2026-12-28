import { useId, useMemo, useState } from "react";
import { useFollows } from "../../api/market";
import type { Follow } from "../../api/marketTypes";
import { useSortedNews } from "../../api/news";
import { NEWS_LISTS, type News, type NewsListKey } from "../../api/newsTypes";
import { errorMessage } from "../../api/client";
import type { Portfolio } from "../../api/types";
import { GlassCard } from "../../components/GlassCard";
import { Panel } from "../../components/Layout";
import { MagneticButton } from "../../components/MagneticButton";
import { Segmented } from "../../components/Segmented";
import { SortBar } from "../../components/SortBar";
import { formatDateTime } from "../../lib/format";
import { effectiveOrder } from "../../lib/sort";
import { useServerSort, useSort, withCount } from "../../lib/useSort";
import { NewsList } from "./NewsList";
import { NewsPanelSkeleton } from "./NewsSkeleton";
import { NEWS_SORT, newsOrder, newsSubtitle } from "./newsSort";
import { NEWS_LIST_LABEL, newsHeadline } from "./newsStory";
import { symbolReader } from "./newsSymbols";
import { Uncovered } from "./Uncovered";
import { useNewsListChoice } from "./useNewsListChoice";
import "./news.css";

const LIST_OPTIONS = NEWS_LISTS.map((id) => ({ id, label: NEWS_LIST_LABEL[id] }));

const byName = (a: string, b: string) => a.localeCompare(b);

/** Os tickers da B3 da carteira, sem repetir, em ordem. */
function heldSymbols(portfolio: Portfolio): string[] {
  const symbols = portfolio.assets.flatMap((a) => (a.symbol !== null && a.listed_on_b3 && !a.treasury ? [a.symbol] : []));
  return [...new Set(symbols)].sort(byName);
}

/** Os seguidos que a pessoa não tem na carteira, em ordem. */
function followedSymbols(follows: readonly Follow[], portfolio: Portfolio): string[] {
  const held = new Set(portfolio.assets.map((a) => a.symbol));
  return follows.flatMap(({ symbol }) => (held.has(symbol) ? [] : [symbol])).sort(byName);
}

type NoNewsProps = { list: NewsListKey; news: News; empty: boolean };

/** O que dizer no lugar das manchetes: sem ativo na lista, ainda na primeira busca, ou nada guardado. */
function NoNews({ list, news, empty }: Readonly<NoNewsProps>) {
  if (empty && list === "holdings") {
    return (
      <p className="field__hint">
        Você ainda não tem ativos da B3 na carteira. As manchetes aparecem aqui quando houver um, cadastrado em{" "}
        <a className="link-btn" href="#/carteira">
          Carteira
        </a>
        .
      </p>
    );
  }
  if (empty && list === "follows") {
    return (
      <p className="field__hint">
        Você não segue nenhum papel fora da sua carteira. As notícias do que você seguir aparecem aqui.{" "}
        <a className="link-btn" href="#/mercado/rastreador">
          Abrir o Rastreador
        </a>
      </p>
    );
  }
  if (news.updated === null) return <p className="field__hint">Elas aparecem aqui em alguns minutos. A fonte é conferida a cada 6 horas.</p>;
  return <p className="field__hint">{NOTHING_KEPT[list]}</p>;
}

const NOTHING_KEPT: Record<NewsListKey, string> = {
  holdings: "Nenhuma manchete guardada: a fonte é conferida a cada 6 horas, e só entra a que cita o ticker ou o nome do ativo.",
  follows: "Nenhuma manchete guardada: a fonte é conferida a cada 6 horas, e só entra a que cita o ticker ou o nome do ativo.",
  market: "Nenhuma manchete guardada: a fonte é conferida a cada 6 horas.",
};

/** O título do painel: a conclusão, ou que a primeira busca ainda não acabou. */
function panelTitle(news: News, list: NewsListKey, symbol: string | null, empty: boolean): string {
  if (news.updated === null && news.items.length === 0 && !empty) return "Buscando as notícias";
  return newsHeadline(news.total, news.by_symbol, news.days, symbol, list);
}

type SymbolFilterProps = { symbols: readonly string[]; value: string | null; onChange: (symbol: string | null) => void };

/** O filtro por ativo. Não existe em "Mercado em geral", que não é de ativo nenhum. */
function SymbolFilter({ symbols, value, onChange }: Readonly<SymbolFilterProps>) {
  const id = useId();
  if (symbols.length === 0) return null;
  return (
    <div className="field">
      <label htmlFor={id} className="field__label">
        Ativo
      </label>
      <select id={id} className="text-input" value={value ?? ""} onChange={(event) => onChange(event.target.value || null)}>
        <option value="">Todos</option>
        {symbols.map((symbol) => (
          <option key={symbol} value={symbol}>
            {symbol}
          </option>
        ))}
      </select>
    </div>
  );
}

/** Os tickers que o filtro oferece em cada lista. */
function useListSymbols(list: NewsListKey, portfolio: Portfolio): string[] {
  const follows = useFollows().data?.follows;
  return useMemo(() => {
    if (list === "market") return [];
    return list === "holdings" ? heldSymbols(portfolio) : followedSymbols(follows ?? [], portfolio);
  }, [list, portfolio, follows]);
}

type ListPanelProps = { list: NewsListKey; portfolio: Portfolio };

/**
 * Uma lista de notícias: da mais nova para a mais velha ou na ordem escolhida (o
 * servidor ordena antes de cortar nas 100), com o filtro por ativo. O título é a
 * conclusão (quantas, e qual ativo aparece mais), contada na janela inteira: não
 * muda com a ordem.
 */
function ListPanel({ list, portfolio }: Readonly<ListPanelProps>) {
  const [symbol, setSymbol] = useState<string | null>(null);
  const symbols = useListSymbols(list, portfolio);
  const read = useMemo(() => symbolReader(portfolio.assets), [portfolio.assets]);
  const requested = useSort(NEWS_SORT, { count: 0, server: true });
  const news = useSortedNews(list, symbol, newsOrder(requested.state));
  useServerSort(requested, news);
  // A ordem que falha não tira a lista da tela: no quadro da falha, antes de a ordem voltar, fica a última que chegou.
  const [last, setLast] = useState(news.data);
  if (news.data && news.data !== last) setLast(news.data);
  const data = news.data ?? (requested.pending ? last : undefined);
  // O "Ordenar por" conta as manchetes sem o filtro de ativo, para não piscar enquanto a pessoa filtra.
  const [count, setCount] = useState(0);
  if (symbol === null && news.data && !news.isPlaceholderData && news.data.items.length !== count) setCount(news.data.items.length);
  const sort = withCount(requested, count);

  if (!data && news.isPending) return <NewsPanelSkeleton />;
  if (!data) {
    return (
      <GlassCard as="section" className="state-card" role="alert">
        <h2 className="state-card__title">Não consegui carregar as notícias</h2>
        <p className="state-card__text">{errorMessage(news.error)}</p>
        <MagneticButton onClick={() => void news.refetch()}>Tentar de novo</MagneticButton>
      </GlassCard>
    );
  }
  const { items, updated } = data;
  const empty = list !== "market" && symbols.length === 0 && data.uncovered.length === 0;
  const order = effectiveOrder(NEWS_SORT, requested.displayed) ?? NEWS_SORT.defaultIs;
  return (
    <Panel
      title={panelTitle(data, list, symbol, empty)}
      subtitle={order ? newsSubtitle(order, items.length, data.total, symbol) : undefined}
      info={
        <>
          Só o título, o veículo, a data, a capa e o link de cada matéria; o texto fica no site de quem publicou. Nas suas
          posições e no que você segue, a busca é pelo ticker, no feed público do Google Notícias, e uma manchete só entra
          quando cita o ticker ou o nome do ativo. As do mercado vêm dos portais. A fonte é conferida a cada 6 horas
          {updated ? ` (última vez em ${formatDateTime(updated)})` : ""}.
        </>
      }
      infoLabel="De onde vêm as notícias"
      className="news-panel"
    >
      <div className="news-panel__filter">
        <SymbolFilter symbols={symbols} value={symbol} onChange={setSymbol} />
        <SortBar sort={sort} />
      </div>
      {items.length === 0 ? (
        <NoNews list={list} news={data} empty={empty} />
      ) : (
        <NewsList items={items} readSymbol={read} sort={sort} busy={news.isPlaceholderData} />
      )}
      {symbol === null && <Uncovered symbols={data.uncovered} />}
    </Panel>
  );
}

/**
 * O painel de Agenda › Notícias: o seletor das três listas (as posições, os
 * seguidos e o mercado) e a lista escolhida. Cada uma monta de novo: a conclusão
 * do título é da lista que está na tela, nunca da anterior.
 */
export function NewsPanel({ portfolio }: Readonly<{ portfolio: Portfolio }>) {
  const [list, chooseList] = useNewsListChoice();
  return (
    <>
      <Segmented label="De quem são as notícias" className="news-lists" options={LIST_OPTIONS} value={list} onChange={chooseList} />
      <ListPanel key={list} list={list} portfolio={portfolio} />
    </>
  );
}
