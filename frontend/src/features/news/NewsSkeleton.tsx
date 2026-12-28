import { GlassCard } from "../../components/GlassCard";
import { Skeleton } from "../../components/Skeleton";
import { cx } from "../../lib/cx";
import type { NewsCoverSize } from "./NewsCover";
import "./news.css";

type NewsCardSkeletonProps = {
  size: NewsCoverSize;
  /** Guarda a linha dos papéis citados. Fica de fora onde a maioria não tem: o mercado em geral. */
  symbols?: boolean;
};

/**
 * O cartão de uma matéria enquanto ela não chega: a capa no mesmo 16:9 e as
 * linhas do texto na altura das de verdade (o título em duas, o veículo e os
 * papéis), para a lista não pular.
 */
export function NewsCardSkeleton({ size, symbols = true }: Readonly<NewsCardSkeletonProps>) {
  return (
    <span className={cx("news-card", `news-card--${size}`)} aria-hidden="true">
      <span className={cx("news-cover", "news-cover--waiting", `news-cover--${size}`)}>
        <Skeleton height="100%" radius={0} />
      </span>
      <span className="news-card__text">
        <span className="news-card__title news-card__title--waiting">
          <Skeleton height="1em" width="94%" radius={6} />
          <Skeleton height="1em" width="62%" radius={6} />
        </span>
        <span className="news-card__meta news-card__meta--waiting">
          <Skeleton height="1em" width="38%" radius={6} />
        </span>
        {symbols && (
          <span className="news-card__symbols">
            <span className="news-symbol news-symbol--waiting">
              <Skeleton height="100%" radius={999} />
            </span>
          </span>
        )}
      </span>
    </span>
  );
}

const ROWS = [1, 2, 3, 4, 5, 6];

/** A lista de Agenda › Notícias enquanto carrega. */
export function NewsPanelSkeleton() {
  return (
    <GlassCard as="section" className="panel" aria-label="Notícias">
      <output className="news-list" aria-label="Carregando as notícias">
        {ROWS.map((row) => (
          <NewsCardSkeleton key={row} size="compact" />
        ))}
      </output>
    </GlassCard>
  );
}
