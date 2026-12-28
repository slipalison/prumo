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
import { Skeleton } from "../../components/Skeleton";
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
import { StatLabel, StatMissing, StatWaiting } from "./StatParts";
import "./panel.css";

const PATRIMONY_INFO =
  "A linha sob o número é quanto o patrimônio andou desde o fechamento do último dia do mês anterior. Inclui os aportes e os proventos recebidos; a rentabilidade do mês, ao lado, descarta o aporte.";

const RETURN_INFO =
  "Rentabilidade do mês pelo método de cotas (TWR): só o que preço e proventos fizeram, sem o aporte. Mede do fechamento do mês anterior até o último dia da série. O CDI é o acumulado na mesma janela, até a última taxa publicada (a de hoje sai amanhã). O mês anterior está inteiro: um mês em andamento contra um fechado tende a mostrar menos.";

/** O mês do resumo: `null` enquanto não chega e quando a série ainda não começou. */
function useMonth() {
  const query = usePanelMonth();
  return { query, month: query.data?.as_of == null ? null : query.data };
}

/** O patrimônio ao vivo, com a variação do mês embaixo (contra o fim do mês anterior). `href`: para onde o rótulo leva. */
export function PatrimonyCard({ portfolio, href }: Readonly<{ portfolio: Portfolio; href?: string }>) {
  const { query, month } = useMonth();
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
    <section className="stat-card stat-card--hero" aria-label="Patrimônio">
      <StatLabel
        href={href}
        tip={change && <InfoTip label="Sobre a variação do patrimônio no mês" align="start">{PATRIMONY_INFO}</InfoTip>}
      >
        Patrimônio
      </StatLabel>
      <div className="portfolio__total-line">
        <CountUp value={portfolio.total_value} className="display-number" />
        <TrendMark value={portfolio.total_value} />
      </div>
      {query.isPending && (
        <span className="stat-card__detail stat-card__detail--waiting">
          <Skeleton height="1em" width="16ch" radius={6} />
        </span>
      )}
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
    </section>
  );
}

const RETURN_LABEL = "Rentabilidade no mês";

/**
 * A rentabilidade do mês (TWR), contra a do mês anterior; o sentido vem
 * escrito. O lugar existe desde o primeiro quadro: carregando, o esqueleto; sem
 * série ou com a rota fora, o travessão e o motivo. `href`: para onde o rótulo leva.
 */
export function ReturnCard({ href }: Readonly<{ href?: string }>) {
  const { query, month } = useMonth();
  return (
    <section className="stat-card month-return" aria-label={RETURN_LABEL}>
      <StatLabel
        href={href}
        tip={
          <InfoTip label={`Sobre ${RETURN_LABEL}`} align="start">
            {RETURN_INFO}
          </InfoTip>
        }
      >
        {RETURN_LABEL}
      </StatLabel>
      {query.isPending && <StatWaiting label="Carregando a rentabilidade do mês" lines={2} />}
      {query.isError && !query.data && <StatMissing reason="Não consegui carregar o mês agora." onRetry={() => void query.refetch()} />}
      {query.data && <MonthReturn month={month} />}
    </section>
  );
}

/** O número do mês e com o que se compara: o CDI, quando já há taxa, e o mês anterior. */
function MonthReturn({ month }: Readonly<{ month: PanelMonth | null }>) {
  const current = month?.current_return;
  if (!month || !current) return <StatMissing reason="Ainda sem dias para medir neste mês." />;
  const previousName = monthName(previousMonthStart(month.month_starts_on));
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
      <>
        <strong className={cx("stat-card__value", direction === "above" && "is-up", direction === "below" && "is-down")}>
          <DeltaArrow direction={direction} />
          {formatSignedPercent(current.return_percent, 2)}
        </strong>
        <span className="stat-card__detail">{previousText}</span>
      </>
    );
  }
  // Com o CDI, a comparação com ele é a resposta (como no Desempenho): ela leva a seta e o tom;
  // o número fica sem cor, com o sinal escrito.
  const ofCdi = percentOf(current.return_percent, cdi);
  return (
    <>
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
    </>
  );
}

/**
 * O resumo da Carteira, num bloco só (uma moldura, não cinco): o patrimônio em
 * destaque, com a variação do mês, e quatro números de mesmo peso — o
 * resultado do dia, a rentabilidade do mês, o lucro total e a Análise (com
 * quantos ativos estão abaixo do ideal). Vem logo depois da resposta da tela
 * (a distância da meta): é contexto, não a resposta. As altas e baixas do dia
 * ficam abertas na coluna ao lado das classes (`TodayPanel`). Cada número diz
 * contra o quê se compara; com os valores ocultos, os reais viram máscara e o
 * sentido deles some.
 */
export function PortfolioStrip({ portfolio }: Readonly<{ portfolio: Portfolio }>) {
  return (
    <GlassCard as="section" className="portfolio__strip" aria-label="Resumo da carteira">
      <PatrimonyCard portfolio={portfolio} />
      <DayResultCard assets={portfolio.assets} />
      <ReturnCard />
      <ProfitSummary profit={portfolio.profit} />
      <AnalysisSummary belowIdeal={hasIdeal(portfolio.assets) ? countBelowIdeal(portfolio.assets) : null} />
    </GlassCard>
  );
}
