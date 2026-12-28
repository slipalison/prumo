import { useState } from "react";
import { NEWS_LISTS, type NewsListKey } from "../../api/newsTypes";
import { replaceHash } from "../../lib/historyEntry";
import { hashQuery, useHash } from "../../lib/route";
import { useViewChoice } from "../../lib/viewChoice";
import { newsListHref, newsListOf } from "./newsStory";

/** O nome da escolha guardada neste aparelho (`prumo.view.agenda.noticias`). */
export const NEWS_LIST_VIEW = "agenda.noticias";

/**
 * A lista aberta em Agenda › Notícias: a do endereço (`?lista=mercado`, para
 * onde o "Ver todas" do Início leva) ou a última escolhida aqui. Trocar escreve
 * o endereço no lugar, sem entrada nova no histórico, e lembra a escolha.
 */
export function useNewsListChoice(): [NewsListKey, (list: NewsListKey) => void] {
  const [kept, keep] = useViewChoice<NewsListKey>(NEWS_LIST_VIEW, NEWS_LISTS, "holdings");
  const asked = newsListOf(hashQuery(useHash()));
  const [seen, setSeen] = useState(asked);
  const [list, setList] = useState(asked ?? kept);
  // Um link para outra lista com a tela aberta: o endereço novo manda.
  if (asked !== seen) {
    setSeen(asked);
    if (asked !== null) setList(asked);
  }
  const choose = (next: NewsListKey) => {
    setList(next);
    keep(next);
    replaceHash(newsListHref(next));
  };
  return [list, choose];
}
