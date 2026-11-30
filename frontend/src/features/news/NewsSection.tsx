import { useId } from "react";
import { useNews } from "../../api/news";
import { InfoTip } from "../../components/InfoTip";
import { Skeleton } from "../../components/Skeleton";
import { formatDateTime } from "../../lib/format";
import { NewsList } from "./NewsList";
import { newsAnswer } from "./newsStory";
import "./news.css";

/** Quantas manchetes a seção da folha mostra (a Agenda mostra todas do período). */
const SHOWN = 6;

/**
 * As notícias de um ticker, na folha do ativo (e em qualquer página de ativo):
 * recebe o `symbol`, nunca um ativo da carteira. Falha ou fonte sem notícia
 * nunca vira erro na folha; a seção só diz que não há.
 */
export function NewsSection({ symbol }: Readonly<{ symbol: string }>) {
  const headingId = useId();
  const news = useNews(symbol);
  const items = news.data?.items ?? [];
  return (
    <section className="news-section" aria-labelledby={headingId}>
      <div className="news-section__head">
        <h3 id={headingId} className="section-title">
          Notícias
        </h3>
        <InfoTip label="De onde vêm as notícias" align="start">
          Só o título, o veículo, a data e o link da matéria, do feed público de busca do Google Notícias (o ticker é o que se
          pergunta). Uma manchete só entra quando cita o ticker ou o nome do ativo. A fonte é conferida a cada 6 horas
          {news.data?.updated ? ` (última vez em ${formatDateTime(news.data.updated)})` : ""}. O Prumo informa, não recomenda.
        </InfoTip>
      </div>
      {news.isPending && <Skeleton height={64} radius={14} />}
      {news.isError && <p className="field__hint">Não consegui carregar as notícias agora.</p>}
      {news.data && (
        <>
          <p className="field__hint">{newsAnswer(items, news.data.days, symbol)}</p>
          {items.length > 0 && <NewsList items={items.slice(0, SHOWN)} showSymbols={false} />}
        </>
      )}
    </section>
  );
}
