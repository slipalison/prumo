import type { Asset } from "../../api/types";
import { usePortfolioScope, useIsAllScope } from "../../app/portfolioScope";
import { Skeleton } from "../../components/Skeleton";
import { cx } from "../../lib/cx";
import { useMoney } from "../../lib/privacy";
import { countingText, isCounting } from "../portfolio/dayMoment";
import { DAY_UNREAD, dayAnswer, extremesText, NO_BASE_TEXT, NO_QUOTE_TEXT } from "./homeStory";
import { useHomeDay, type HomeDay } from "./useHomeDay";

/** O que a frase diz quando não há número: não deu para medir, não há cotação ou não há base. */
function missingText(day: HomeDay): string | null {
  if (day.isError) return DAY_UNREAD;
  if (day.quoted === 0) return NO_QUOTE_TEXT;
  return day.total === null ? NO_BASE_TEXT : null;
}

/**
 * A resposta da tela, em palavras: quanto a carteira andou no dia e quem puxou.
 * O lugar dela tem a altura final desde o primeiro quadro.
 */
export function DayAnswer({ assets }: Readonly<{ assets: Asset[] }>) {
  const day = useHomeDay(assets);
  const money = useMoney();
  const all = useIsAllScope();
  const { portfolios } = usePortfolioScope();
  const className = cx("home-answer", isCounting(day.expected) && "home-answer--counting");
  if (day.isPending) {
    return (
      <span className={className} aria-busy="true">
        <Skeleton height="1em" width="min(38ch, 92%)" radius={6} />
      </span>
    );
  }
  const missing = missingText(day);
  if (missing !== null || day.total === null || day.moment === null) return <span className="home-answer">{missing}</span>;
  const [up] = day.ranking.up;
  const [down] = day.ranking.down;
  const extremes = extremesText(up && { symbol: up.symbol, percent: up.changePercent }, down && { symbol: down.symbol, percent: down.changePercent });
  const answer = dayAnswer(day.total, day.moment, { all, portfolios: portfolios.length }, money, countingText(day.movers, day.moment));
  return (
    <span className={className}>
      <strong className="home-answer__lead">{answer}</strong> {extremes}
    </span>
  );
}
