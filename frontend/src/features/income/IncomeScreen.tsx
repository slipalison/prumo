import { useState, type ReactNode } from "react";
import { errorMessage } from "../../api/client";
import { useIncomeEvents, useIncomeSummary } from "../../api/incomeQueries";
import type { IncomeEvent, IncomeSummary } from "../../api/incomeTypes";
import type { Portfolio } from "../../api/types";
import { Delta } from "../../components/Delta";
import { GlassCard } from "../../components/GlassCard";
import { IconPlus } from "../../components/icons";
import { Grid, Page, PageHeader, Panel, StatStrip, type Stat } from "../../components/Layout";
import { MagneticButton } from "../../components/MagneticButton";
import { Skeleton } from "../../components/Skeleton";
import { isoMonthLabel } from "../../lib/dates";
import { formatPercent, plural } from "../../lib/format";
import { shiftMonth } from "../../lib/incomeHistory";
import { payerKey } from "../../lib/income";
import type { Money } from "../../lib/money";
import { useMoney } from "../../lib/privacy";
import { yieldText } from "../../lib/yieldOnCost";
import { AddIncomeSheet } from "./AddIncomeSheet";
import { PendingEventsCard } from "../incomeAuto/PendingEvents";
import { unusualIncomeTag } from "../agenda/incomeTagSlot";
import { EstimateCard } from "./EstimateCard";
import { IncomeGoalCard } from "./IncomeGoalCard";
import { CHANGE_EPSILON, changePercent, incomeAnswer, monthlySubtitle, monthlyTitle } from "./incomeStory";
import { EventList, UpcomingList } from "./IncomeLists";
import { useIsAllScope } from "../../app/portfolioScope";
import { AllScopeNote } from "../portfolios/AllScope";
import { ScrollRegion } from "./ScrollRegion";
import { MonthlyBars } from "./MonthlyBars";
import { TermText } from "../../components/TermText";
import { INCOME_TERMS } from "./incomeTerms";
import { FilterChip } from "./FilterChip";
import { PayerExplorer } from "./PayerExplorer";

/** Quantos proventos lançados a lista mostra. */
const RECENT = 30;

type IncomeScreenProps = { portfolio: Portfolio };

export function IncomeScreen({ portfolio }: Readonly<IncomeScreenProps>) {
  const all = useIsAllScope();
  const summary = useIncomeSummary();
  const money = useMoney();
  const [adding, setAdding] = useState(false);

  return (
    <Page className="income">
      <PageHeader
        title="Quanto sua carteira paga?"
        summary={summary.data ? incomeAnswer(summary.data, money) : undefined}
        info="Dividendos, JCP e rendimentos: o que você recebeu, o que vem aí e a meta de renda por mês."
        infoLabel="Sobre a tela Renda"
        actions={
          all ? undefined : (
            <MagneticButton onClick={() => setAdding(true)}>
              <IconPlus /> Lançar provento
            </MagneticButton>
          )
        }
      />
      {all && <AllScopeNote action="lançar ou apagar um provento" />}

      {summary.isPending && <Skeleton height={180} radius={22} />}
      {summary.isError && (
        <GlassCard as="section" className="state-card" role="alert">
          <h2 className="state-card__title">Não consegui carregar a renda</h2>
          <p className="state-card__text">{errorMessage(summary.error)}</p>
          <MagneticButton onClick={() => void summary.refetch()}>Tentar de novo</MagneticButton>
        </GlassCard>
      )}
      {summary.data && <Loaded summary={summary.data} />}

      <AddIncomeSheet
        open={adding && !all}
        onClose={() => setAdding(false)}
        assets={portfolio.assets}
        today={summary.data?.today ?? new Date().toISOString().slice(0, 10)}
      />
    </Page>
  );
}

/** O pagador de um evento, na mesma chave de "Quem pagou". */
const eventPayerKey = (event: IncomeEvent) => event.asset_id ?? event.symbol ?? event.display_name;

function Loaded({ summary }: Readonly<{ summary: IncomeSummary }>) {
  const money = useMoney();
  const hasPayers = summary.by_payer.length > 0;
  // O pagador que filtra as listas de pagamento (escolhido em "Quem pagou"). Se ele
  // sumiu do resumo (apagaram o último provento), o filtro some junto.
  const [pick, setPick] = useState<string | null>(null);
  const payer = pick ? (summary.by_payer.find((p) => payerKey(p) === pick) ?? null) : null;
  const selected = payer ? payerKey(payer) : null;
  const clear = () => setPick(null);
  const chip = payer && <FilterChip label={payer.label} onClear={clear} />;
  const only = (events: IncomeEvent[]) => (selected === null ? events : events.filter((e) => eventPayerKey(e) === selected));

  const recent = useIncomeEvents({ limit: RECENT, ...(payer?.asset_id ? { asset: payer.asset_id } : {}) });
  const recentShown = recent.data ? only(recent.data) : undefined;
  const upcoming = only(summary.upcoming);
  const estimate = <EstimateCard estimate={summary.estimate} />;
  const goal = summary.goal?.target ?? null;
  const monthly = monthlyTitle(summary.months, summary.today, goal, money);

  return (
    <>
      {/* A meta na coluna larga e os números na estreita: a mesma linha de colunas das outras faixas. */}
      <Grid cols="main-aside" className="income-top">
        <IncomeGoalCard goal={summary.goal} steps={summary.goal_steps} monthlyAverage={summary.monthly_average} estimatedMonthly={summary.estimate.monthly} />
        <section className="income-top__stats" aria-label="Resumo dos últimos 12 meses">
          <StatStrip items={statsOf(summary, money)} />
        </section>
      </Grid>

      {/* O mês a mês e o que vem aí têm a mesma altura: a lista de pagamentos rola por dentro. */}
      <Grid cols="main-aside" className="income-mid">
        <Panel title={monthly} subtitle={<TermText text={monthlySubtitle(summary.months)} marks={INCOME_TERMS} />} className="income-chart">
          <MonthlyBars months={summary.months} today={summary.today} goal={goal} conclusion={monthly} />
        </Panel>
        <div className="income-side">
          <Panel title="Próximos pagamentos" className="income-upcoming" actions={chip}>
            <ScrollRegion className="income-scroll" label="Próximos pagamentos, lista com rolagem">
              <UpcomingList events={upcoming} tag={unusualIncomeTag} {...(payer ? { filteredBy: payer.label } : {})} />
            </ScrollRegion>
          </Panel>
          <PendingEventsCard />
          {!hasPayers && estimate}
        </div>
      </Grid>

      {/* Quem pagou ao lado da estimativa: as duas terminam na mesma linha, sem vazio. */}
      {hasPayers && (
        <Grid cols="main-aside" className="income-explore">
          <PayerExplorer payers={summary.by_payer} total={summary.total_12m} selected={selected} onSelect={setPick} />
          {estimate}
        </Grid>
      )}

      {/* O livro, aberto: é onde se confere e se apaga o que foi lançado (o botão do topo lança). */}
      <Panel
        title="Proventos lançados"
        subtitle={ledgerSubtitle(recentShown?.length)}
        className="income-ledger-panel"
        actions={chip}
      >
        <div className="income-ledger">
          {recent.isPending && <Skeleton height={56} radius={16} />}
          {recent.isError && (
            <p className="field__hint" role="alert">
              Não consegui carregar os proventos agora.{" "}
              <button type="button" className="link-btn" onClick={() => void recent.refetch()}>
                Tentar de novo
              </button>
            </p>
          )}
          {recentShown && <EventList events={recentShown} {...(payer ? { filteredBy: payer.label } : {})} />}
        </div>
      </Panel>
    </>
  );
}

/** O que a lista de lançados mostra: os mais recentes, até `RECENT`. */
function ledgerSubtitle(count: number | undefined): string | undefined {
  if (count === undefined || count === 0) return undefined;
  if (count >= RECENT) return `Os ${RECENT} mais recentes, do mais novo para o mais velho`;
  return `${count} ${plural(count, ["provento", "proventos"])}, do mais novo para o mais velho`;
}

/** Quantos pagamentos a receber a lista traz: o servidor manda até 20. */
const UPCOMING_LIMIT = 20;

/**
 * O recebido de 12 meses: o fato (em dourado), com o `Delta` contra os 12
 * meses antes deles quando o livro cobre essa janela inteira (o servidor manda
 * `null` senão) e ela teve renda. A diferença é em %, então fica com o olho
 * fechado; o R$ dos 12 anteriores, no ⓘ, sai mascarado. Na meta pelo piso, a
 * média por mês vai embaixo.
 */
function receivedStat(summary: IncomeSummary, money: Money): Stat {
  const previous = summary.total_prev_12m;
  const change = changePercent(summary.total_12m, previous);
  const lines: ReactNode[] = [];
  if (change !== null) {
    lines.push(
      <Delta
        key="versus"
        value={change}
        format={(v) => formatPercent(v, 0)}
        reference="dos 12 anteriores"
        epsilon={CHANGE_EPSILON}
      />,
    );
  }
  if (summary.goal?.mode === "floor") {
    lines.push(
      <span key="average" className="income-top__average">
        {money.brl(summary.monthly_average)} por mês, em média
      </span>,
    );
  }
  const first = summary.months[0]?.month;
  const info =
    change !== null && previous !== null && first
      ? `Contra os 12 meses antes deles, de ${isoMonthLabel(shiftMonth(first, -12))} a ${isoMonthLabel(
          shiftMonth(first, -1),
        )}, quando entraram ${money.brl(previous)}: líquido, pela data de pagamento.`
      : undefined;
  return {
    id: "received",
    label: "Recebido em 12 meses",
    value: money.brl(summary.total_12m),
    tone: "gold",
    ...(lines.length > 0 ? { detail: <>{lines}</> } : {}),
    ...(info ? { info } : {}),
  };
}

/**
 * Os três números ao lado da meta. O recebido de 12 meses é o fato
 * (`receivedStat`); a média por mês já é o número da meta, então só aparece
 * aqui quando a meta conta pelo menor mês. O yield on cost é a renda dos 12
 * meses sobre o que foi pago; ativo de custo desconhecido sai da conta, e o
 * número diz que é parcial (o nome de quem ficou de fora está no ⓘ).
 */
function statsOf(summary: IncomeSummary, money: Money): Stat[] {
  const y = summary.yield_on_cost;
  const count = summary.upcoming.length;
  let payments: string | undefined;
  if (count >= UPCOMING_LIMIT) payments = `${UPCOMING_LIMIT} ou mais pagamentos`;
  else if (count > 0) payments = `${count} ${plural(count, ["pagamento", "pagamentos"])}`;
  return [
    receivedStat(summary, money),
    { id: "upcoming", label: "A receber", value: money.brl(summary.upcoming_total), ...(payments ? { detail: payments } : {}) },
    {
      id: "yield",
      label: y.partial ? "Yield on cost (parcial)" : "Yield on cost",
      value: yieldText(y),
      info: (
        <>
          Renda dos últimos 12 meses ({y.basis === "estimate" ? "estimada, não é extrato" : "recebida"}) ÷ o que você pagou. Hoje:{" "}
          {money.brl(y.income_12m)} sobre {money.brl(y.cost)}.
          {y.partial && (
            <>
              {" "}
              Parcial: fica de fora o que está sem preço médio ({y.unknown_cost.join(", ")}). Informe o preço médio na folha do ativo.
            </>
          )}
        </>
      ),
    },
  ];
}
