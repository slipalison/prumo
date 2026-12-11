import { useRef } from "react";
import type { NewsItem } from "../../api/newsTypes";
import { cx } from "../../lib/cx";
import { formatDateTime, formatRelative } from "../../lib/format";
import { staggerIndex } from "../../lib/motion";
import { orderKey } from "../../lib/sort";
import { useReorderGlide } from "../../lib/useReorderGlide";
import type { SortControl } from "../../lib/useSort";
import "./news.css";

type NewsListProps = {
  items: readonly NewsItem[];
  showSymbols?: boolean;
  /** A ordem do servidor (Agenda › Notícias): as manchetes deslizam para a ordem nova quando ela chega. */
  sort?: SortControl<NewsItem>;
  /** A lista nova (outra ordem, outro ativo) a caminho: a de agora fica, um tom abaixo. */
  busy?: boolean;
};

const keyOf = (item: NewsItem) => `${item.url}|${item.published_at}`;

/**
 * As manchetes, na ordem em que chegaram (o padrão é da mais nova para a mais
 * velha): título (o link para a matéria, em outro site, em nova aba), veículo,
 * quando saiu e os tickers que ela cita. Só título, veículo, data e link: o
 * app nunca guarda nem mostra o texto.
 */
export function NewsList({ items, showSymbols = true, sort, busy = false }: Readonly<NewsListProps>) {
  const list = useRef<HTMLUListElement>(null);
  useReorderGlide(list, sort?.enabled ? sort.spec.id : "", `${orderKey(sort?.displayed ?? null)}#${items.map(keyOf).join("\u0001")}`);
  return (
    <ul ref={list} className={cx("news-list", busy && "is-refreshing")} aria-busy={busy || undefined}>
      {items.map((item, index) => (
        // As manchetes entram em cascata (`.m-enter`; da nona em diante, juntas).
        <li key={keyOf(item)} data-key={keyOf(item)} className="news-item m-enter" style={staggerIndex(index)}>
          <a className="news-item__title" href={item.url} target="_blank" rel="noopener noreferrer">
            {item.title}
            <span className="sr-only"> (abre em outra aba)</span>
          </a>
          <span className="news-item__meta">
            {item.outlet && <span className="news-item__outlet">{item.outlet}</span>}
            <time dateTime={item.published_at} title={formatDateTime(item.published_at)}>
              {formatRelative(item.published_at)}
            </time>
            {showSymbols &&
              item.symbols.map((symbol) => (
                <span key={symbol} className="news-item__symbol">
                  {symbol}
                </span>
              ))}
          </span>
        </li>
      ))}
    </ul>
  );
}
