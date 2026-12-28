import { useRef } from "react";
import type { NewsItem } from "../../api/newsTypes";
import { staggerIndex } from "../../lib/motion";
import { orderKey } from "../../lib/sort";
import { useReorderGlide } from "../../lib/useReorderGlide";
import type { SortControl } from "../../lib/useSort";
import { NewsCard } from "./NewsCard";
import { newsKey } from "./newsStory";
import type { SymbolReader } from "./newsSymbols";
import "./news.css";

type NewsListProps = {
  items: readonly NewsItem[];
  /** Quem lê os papéis citados; sem ele (a página e a folha de um ativo), nenhuma etiqueta. */
  readSymbol?: SymbolReader;
  /** A ordem do servidor (Agenda › Notícias): as manchetes deslizam para a ordem nova quando ela chega. */
  sort?: SortControl<NewsItem>;
  /** A lista nova (outra ordem, outro ativo) a caminho: a de agora fica, um tom abaixo. */
  busy?: boolean;
};

/**
 * As manchetes em cartões compactos, na ordem em que chegaram (o padrão é da
 * mais nova para a mais velha). Do mesmo tamanho: aqui a pessoa procura, e
 * tamanhos iguais varrem melhor.
 */
export function NewsList({ items, readSymbol, sort, busy = false }: Readonly<NewsListProps>) {
  const list = useRef<HTMLUListElement>(null);
  useReorderGlide(list, sort?.enabled ? sort.spec.id : "", `${orderKey(sort?.displayed ?? null)}#${items.map(newsKey).join("\u0001")}`);
  return (
    <ul ref={list} className="news-list sort-list" aria-busy={busy || undefined}>
      {items.map((item, index) => (
        // As manchetes entram em cascata (`.m-enter`; da nona em diante, juntas).
        <li key={newsKey(item)} data-key={newsKey(item)} className="news-list__item m-enter" style={staggerIndex(index)}>
          <NewsCard item={item} size="compact" readSymbol={readSymbol} />
        </li>
      ))}
    </ul>
  );
}
