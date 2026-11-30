import { useId, useState } from "react";
import { errorMessage } from "../../api/client";
import { usePanelMonth } from "../../api/panel";
import type { PanelMonth } from "../../api/panelTypes";
import { useRefreshQuotes } from "../../api/queries";
import type { Portfolio } from "../../api/types";
import { CountUp } from "../../components/CountUp";
import { Delta } from "../../components/Delta";
import { GlassCard } from "../../components/GlassCard";
import { IconRefresh } from "../../components/icons";
import { InfoTip } from "../../components/InfoTip";
import { LiveBadge } from "../../components/LiveBadge";
import { TrendMark } from "../../components/PriceFlash";
import { useToast } from "../../components/toastContext";
import { cx } from "../../lib/cx";
import { isoDay } from "../../lib/dates";
import { formatPercent, formatSignedPercent, plural } from "../../lib/format";
import { countBelowIdeal, hasIdeal } from "../../lib/ideal";
import { useLiveStatus } from "../../lib/liveStatus";
import { compare, directionWord, monthName, patrimonyChange, previousMonthStart, signDirection } from "../../lib/panel";
import { useMoney } from "../../lib/privacy";
import { excessOver, percentOf } from "../../lib/story";
import { AnalysisSummary } from "../analysis/AnalysisSummary";
import { DayResultCard } from "./DayResultCard";
import { DeltaArrow } from "./DeltaArrow";
import { ProfitSummary } from "./ProfitSummary";
import { TodayPanel } from "./TodayPanel";
import "./panel.css";

const PATRIMONY_INFO =
  "A linha sob o número é quanto o patrimônio andou desde o fechamento do último dia do mês anterior. Inclui os aportes e os proventos recebidos; a rentabilidade do mês, ao lado, descarta o aporte.";

const RETURN_INFO =
  "Rentabilidade do mês pelo método de cotas (TWR): só o que preço e proventos fizeram, sem o aporte. Mede do fechamento do mês anterior até o último dia da série. O CDI é o acumulado na mesma janela, até a última taxa publicada (a de hoje sai amanhã). O mês anterior está inteiro: um mês em andamento contra um fechado tende a mostrar menos.";

/** O patrimônio ao vivo, com a variação do mês embaixo (contra o fim do mês anterior). */
function PatrimonyCard({ portfolio, month }: Readonly<{ portfolio: Portfolio; month: PanelMonth | null }>) {
  const refresh = useRefreshQuotes();
  const toast = useToast();
  const live = useLiveStatus();
  const money = useMoney();
  const delayedB3 = portfolio.assets.some((a) => a.listed_on_b3 && a.price_source === "quote");
  const change = month ? patrimonyChange(portfolio.total_value, month.previous_month_end?.value ?? null) : null;
  const previousName = month ? monthName(previousMonthStart(month.month_starts_on)) : "";

  const refreshQuotes = () => {
    refresh.mutate(undefined, {
      onSuccess: (result) => {
        const failed = result.failed.length ? ` Sem resposta: ${result.failed.join(", ")}.` : "";
        toast({
          tone: result.failed.length ? "info" : "success",
          message: `${result.refreshed} ${plural(result.refreshed, ["cotação atualizada", "cotações atualizadas"])}.${failed}`,
        });
      },
      onError: (error) => toast({ tone: "error", message: errorMessage(error) }),
    });
  };

  return (
    <GlassCard as="section" className="stat-card stat-card--hero" aria-label="Patrimônio">
      <span className="stat-card__label">
        Patrimônio
        {change && <InfoTip label="Sobre a variação do patrimônio no mês" align="start">{PATRIMONY_INFO}</InfoTip>}
      </span>
      <div className="portfolio__total-line">
        <CountUp value={portfolio.total_value} className="display-number" />
        <TrendMark value={portfolio.total_value} />
      </div>
      {change && (
        <span className="stat-card__detail">
          <Delta
            value={change.delta}
            format={(magnitude) => money.brl(magnitude)}
            reference={`do fim de ${previousName}`}
            equal={`igual ao fim de ${previousName}`}
            hidden={money.hidden}
          />
          {money.hidden && " no mês"}
        </span>
      )}
      <div className="portfolio__quotes">
        <LiveBadge status={live} updatedAt={portfolio.quotes_updated_at} delayedB3={delayedB3} />
        <button
          type="button"
          className={cx("icon-btn icon-btn--sm", refresh.isPending && "is-spinning")}
          aria-label="Atualizar cotações"
          onClick={refreshQuotes}
          disabled={refresh.isPending}
        >
          <IconRefresh />
        </button>
      </div>
    </GlassCard>
  );
}

/** A rentabilidade do mês (TWR), contra a do mês anterior; o sentido vem escrito. */
function ReturnCard({ month }: Readonly<{ month: PanelMonth }>) {
  const previousName = monthName(previousMonthStart(month.month_starts_on));
  const label = "Rentabilidade no mês";
  const current = month.current_return;
  const head = (
    <span className="stat-card__label">
      {label}
      <InfoTip label={`Sobre ${label}`} align="start">
        {RETURN_INFO}
      </InfoTip>
    </span>
  );
  if (!current) {
    return (
      <GlassCard as="section" className="stat-card month-return" aria-label={label}>
        {head}
        <strong className="stat-card__value">—</strong>
        <span className="stat-card__detail">Ainda sem dias para medir neste mês.</span>
      </GlassCard>
    );
  }
  const previous = month.previous_return;
  const since = current.full_window ? "" : ` · desde ${isoDay(current.from)}`;
  let previousText = `Sem ${previousName} para comparar${since}`;
  if (previous) {
    const versus = compare(current.return_percent, previous.return_percent, 0.005);
    const word = versus === "equal" ? "igual a" : `${directionWord(versus)} de`;
    previousText = `${word} ${previousName} (${formatSignedPercent(previous.return_percent, 2)})${since}`;
  }
  const cdi = current.cdi_percent;
  if (cdi === null) {
    // Sem o CDI do mês (os primeiros dias, antes de sair a taxa): compara com o mês anterior,
    // e o número leva o tom do próprio sinal.
    const direction = signDirection(current.return_percent, 0.005);
    return (
      <GlassCard as="section" className="stat-card month-return" aria-label={label}>
        {head}
        <strong className={cx("stat-card__value", direction === "above" && "is-up", direction === "below" && "is-down")}>
          <DeltaArrow direction={direction} />
          {formatSignedPercent(current.return_percent, 2)}
        </strong>
        <span className="stat-card__detail">{previousText}</span>
      </GlassCard>
    );
  }
  // Com o CDI, a comparação com ele é a resposta (como no Desempenho): ela leva a seta e o tom;
  // o número fica sem cor, com o sinal escrito.
  const ofCdi = percentOf(current.return_percent, cdi);
  return (
    <GlassCard as="section" className="stat-card month-return" aria-label={label}>
      {head}
      <strong className="stat-card__value">{formatSignedPercent(current.return_percent, 2)}</strong>
      <span className="stat-card__detail">
        <Delta
          value={excessOver(current.return_percent, cdi)}
          format={(v) => formatPercent(v, 2)}
          reference="do CDI no mês"
          equal="igual ao CDI no mês"
          note={ofCdi === null ? undefined : `(${formatPercent(ofCdi, 0)} do CDI)`}
        />
      </span>
      <span className="stat-card__detail month-return__previous">{previousText}</span>
    </GlassCard>
  );
}

/**
 * A faixa única do topo da Carteira, cinco números: o patrimônio (com a
 * variação do mês), o resultado do dia (com as altas e baixas a um toque), a
 * rentabilidade do mês, o lucro total e a Análise (com quantos ativos estão
 * abaixo do ideal). Proventos e aporte do mês moram na Renda e no histórico de
 * aportes. Cada número diz contra o quê se compara; com os valores ocultos, os
 * reais viram máscara e o sentido deles some.
 */
export function PortfolioStrip({ portfolio }: Readonly<{ portfolio: Portfolio }>) {
  const monthQuery = usePanelMonth();
  const month = monthQuery.data?.as_of == null ? null : monthQuery.data;
  const [moversOpen, setMoversOpen] = useState(false);
  const moversId = useId();

  return (
    <>
      <div className="portfolio__strip">
        <PatrimonyCard portfolio={portfolio} month={month} />
        <DayResultCard
          assets={portfolio.assets}
          moversId={moversId}
          moversOpen={moversOpen}
          onToggleMovers={() => setMoversOpen((open) => !open)}
        />
        {month && <ReturnCard month={month} />}
        <ProfitSummary profit={portfolio.profit} />
        <AnalysisSummary belowIdeal={hasIdeal(portfolio.assets) ? countBelowIdeal(portfolio.assets) : null} />
      </div>
      {moversOpen && <TodayPanel id={moversId} assets={portfolio.assets} />}
    </>
  );
}
