import type { NewsItem } from "../../api/newsTypes";
import { formatDateTime, formatRelative } from "../../lib/format";
import { staggerIndex } from "../../lib/motion";
import "./news.css";

/**
 * As manchetes, da mais nova para a mais velha: título (o link para a matéria,
 * em outro site, em nova aba), veículo, quando saiu e os tickers que ela cita.
 * Só título, veículo, data e link: o app nunca guarda nem mostra o texto.
 */
export function NewsList({ items, showSymbols = true }: Readonly<{ items: readonly NewsItem[]; showSymbols?: boolean }>) {
  return (
    <ul className="news-list">
      {items.map((item, index) => (
        // As manchetes entram em cascata (`.m-enter`; da nona em diante, juntas).
        <li key={`${item.url}|${item.published_at}`} className="news-item m-enter" style={staggerIndex(index)}>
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
