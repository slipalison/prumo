import type { NewsItem } from "../../api/newsTypes";
import { AssetIcon } from "../../components/AssetIcon";
import { ExternalLink } from "../../components/ExternalLink";
import { cx } from "../../lib/cx";
import { formatDateTime } from "../../lib/format";
import { NewsCover, type NewsCoverSize } from "./NewsCover";
import { isWebAddress, newsAge } from "./newsStory";
import type { NewsSymbol, SymbolReader } from "./newsSymbols";
import "./news.css";

type NewsCardProps = {
  item: NewsItem;
  size: NewsCoverSize;
  /**
   * Quem lê os papéis citados. Sem ele (a página e a folha de um ativo), nem
   * etiqueta nem logo na capa: seis vezes o mesmo papel não diria nada.
   */
  readSymbol?: SymbolReader;
};

/** Um papel citado: o link para a página dele, ou texto quando o Prumo não tem uma. */
function SymbolTag({ symbol, assetClass, href }: Readonly<NewsSymbol>) {
  const content = (
    <>
      <AssetIcon symbol={symbol} assetClass={assetClass} size="sm" />
      {symbol}
    </>
  );
  if (href === null) return <span className="news-symbol">{content}</span>;
  return (
    <a className="news-symbol news-symbol--link" href={href}>
      {content}
    </a>
  );
}

/**
 * Uma matéria: a capa, o título inteiro (o link para o site do veículo, em outra
 * aba), o veículo, há quanto tempo saiu e os papéis citados. A área do link do
 * título cobre o cartão; os papéis são links irmãos, por cima. Título e veículo
 * são texto de fora: sempre texto, e link só para endereço `https`.
 */
export function NewsCard({ item, size, readSymbol }: Readonly<NewsCardProps>) {
  const symbols = readSymbol ? item.symbols.map(readSymbol) : [];
  return (
    <article className={cx("news-card", `news-card--${size}`)}>
      <NewsCover cover={item.cover} symbols={symbols} outlet={item.outlet} size={size} />
      <div className="news-card__text">
        <p className="news-card__title">
          {isWebAddress(item.url) ? (
            <ExternalLink href={item.url} className="news-card__link">
              {item.title}
            </ExternalLink>
          ) : (
            item.title
          )}
        </p>
        <p className="news-card__meta">
          {item.outlet !== null && (
            <>
              <span className="news-card__outlet">{item.outlet}</span>
              <span aria-hidden="true">·</span>
            </>
          )}
          <time dateTime={item.published_at} title={formatDateTime(item.published_at)}>
            {newsAge(item.published_at)}
          </time>
        </p>
        {symbols.length > 0 && (
          <div className="news-card__symbols">
            <span className="sr-only">Papéis citados: </span>
            {symbols.map((symbol) => (
              <SymbolTag key={symbol.symbol} {...symbol} />
            ))}
          </div>
        )}
      </div>
    </article>
  );
}
