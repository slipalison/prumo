import { GlassCard } from "../../components/GlassCard";
import { Skeleton } from "../../components/Skeleton";
import { cx } from "../../lib/cx";
import type { NewsCoverSize } from "./NewsCover";
import "./news.css";

/** O cartão de uma matéria enquanto ela não chega: a capa no mesmo 16:9 e as linhas do título. */
export function NewsCardSkeleton({ size }: Readonly<{ size: NewsCoverSize }>) {
  return (
    <span className={cx("news-card", `news-card--${size}`)} aria-hidden="true">
      <span className={cx("news-cover", "news-cover--waiting", `news-cover--${size}`)}>
        <Skeleton height="100%" radius={0} />
      </span>
      <span className="news-card__text">
        <Skeleton height={16} width="94%" radius={6} />
        <Skeleton height={16} width="62%" radius={6} />
        <Skeleton height={12} width="38%" radius={6} />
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
