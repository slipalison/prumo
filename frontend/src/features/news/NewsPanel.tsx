import { useId, useMemo, useState } from "react";
import { useSortedNews } from "../../api/news";
import { errorMessage } from "../../api/client";
import type { Portfolio } from "../../api/types";
import { GlassCard } from "../../components/GlassCard";
import { Panel } from "../../components/Layout";
import { MagneticButton } from "../../components/MagneticButton";
import { Skeleton } from "../../components/Skeleton";
import { SortBar } from "../../components/SortBar";
import { formatDateTime } from "../../lib/format";
import { effectiveOrder } from "../../lib/sort";
import { useServerSort, useSort, withCount } from "../../lib/useSort";
import { NewsList } from "./NewsList";
import { NEWS_SORT, newsOrder, newsSubtitle } from "./newsSort";
import { newsHeadline } from "./newsStory";
import "./news.css";

/** Os tickers da B3 da carteira, sem repetir, em ordem. */
function heldSymbols(portfolio: Portfolio): string[] {
  const symbols = portfolio.assets.flatMap((a) => (a.symbol !== null && a.listed_on_b3 && !a.treasury ? [a.symbol] : []));
  return [...new Set(symbols)].sort((a, b) => a.localeCompare(b));
}

/**
 * O painel de Agenda › Notícias dos seus ativos: as manchetes dos ativos da
 * carteira (da B3), da mais nova para a mais velha ou na ordem escolhida (o
 * servidor ordena antes de cortar nas 100), com o filtro por ativo. O título é
 * a conclusão (quantas, e qual ativo aparece mais), contada na janela inteira:
 * não muda com a ordem.
 */
export function NewsPanel({ portfolio }: Readonly<{ portfolio: Portfolio }>) {
  const selectId = useId();
  const [symbol, setSymbol] = useState<string | null>(null);
  const symbols = useMemo(() => heldSymbols(portfolio), [portfolio]);
  const requested = useSort(NEWS_SORT, { count: 0, server: true });
  const news = useSortedNews(symbol, newsOrder(requested.state));
  useServerSort(requested, news);
  // A ordem que falha não tira a lista da tela: no quadro da falha, antes de a ordem voltar, fica a última que chegou.
  const [last, setLast] = useState(news.data);
  if (news.data && news.data !== last) setLast(news.data);
  const data = news.data ?? (requested.pending ? last : undefined);
  // O "Ordenar por" conta as manchetes sem o filtro de ativo, para não piscar enquanto a pessoa filtra.
  const [count, setCount] = useState(0);
  if (symbol === null && news.data && !news.isPlaceholderData && news.data.items.length !== count) setCount(news.data.items.length);
  const sort = withCount(requested, count);

  if (!data && news.isPending) return <Skeleton height={240} radius={22} />;
  if (!data) {
    return (
      <GlassCard as="section" className="state-card" role="alert">
        <h2 className="state-card__title">Não consegui carregar as notícias</h2>
        <p className="state-card__text">{errorMessage(news.error)}</p>
        <MagneticButton onClick={() => void news.refetch()}>Tentar de novo</MagneticButton>
      </GlassCard>
    );
  }
  const { items, days, updated } = data;
  const order = effectiveOrder(NEWS_SORT, requested.displayed) ?? NEWS_SORT.defaultIs;
  return (
    <Panel
      title={newsHeadline(data.total, data.by_symbol, days, symbol)}
      subtitle={order ? newsSubtitle(order, items.length, data.total, symbol) : undefined}
      info={
        <>
          Só o título, o veículo, a data e o link de cada matéria, do feed público de busca do Google Notícias; o texto fica
          no site de quem publicou. O único dado que sai do Prumo é o ticker de cada ativo. Uma manchete só entra quando cita
          o ticker ou o nome do ativo. A fonte é conferida a cada 6 horas
          {updated ? ` (última vez em ${formatDateTime(updated)})` : ""}.
        </>
      }
      infoLabel="De onde vêm as notícias"
      className="news-panel"
    >
      <div className="news-panel__filter">
        <div className="field">
          <label htmlFor={selectId} className="field__label">
            Ativo
          </label>
          <select id={selectId} className="text-input" value={symbol ?? ""} onChange={(event) => setSymbol(event.target.value || null)}>
            <option value="">Todos</option>
            {symbols.map((s) => (
              <option key={s} value={s}>
                {s}
              </option>
            ))}
          </select>
        </div>
        <SortBar sort={sort} />
      </div>
      {items.length === 0 ? (
        <p className="field__hint">
          {symbols.length === 0 ? (
            <>
              Você ainda não tem ativos da B3 na carteira. As manchetes aparecem aqui quando houver um, cadastrado em{" "}
              <a className="link-btn" href="#/carteira">
                Carteira
              </a>
              .
            </>
          ) : (
            "Nenhuma manchete guardada ainda: a fonte é conferida a cada 6 horas, e só entra a que cita o ticker ou o nome do ativo."
          )}
        </p>
      ) : (
        <NewsList items={items} showSymbols={symbol === null} sort={sort} busy={news.isPlaceholderData} />
      )}
    </Panel>
  );
}
