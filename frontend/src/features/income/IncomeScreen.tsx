import { useState, type ReactNode } from "react";
import { errorMessage } from "../../api/client";
import { useIncomeEvents, useIncomeSummary } from "../../api/incomeQueries";
import type { IncomeEvent, IncomeFilters, IncomeSummary } from "../../api/incomeTypes";
import type { Portfolio } from "../../api/types";
import { Delta } from "../../components/Delta";
import { GlassCard } from "../../components/GlassCard";
import { IconPlus } from "../../components/icons";
import { Grid, Page, PageHeader, Panel, StatStrip, type Stat } from "../../components/Layout";
import { MagneticButton } from "../../components/MagneticButton";
import { Skeleton } from "../../components/Skeleton";
import { SortBar } from "../../components/SortBar";
import { isoMonthLabel } from "../../lib/dates";
import { formatPercent, plural } from "../../lib/format";
import { shiftMonth } from "../../lib/incomeHistory";
import { payerKey } from "../../lib/income";
import type { Money } from "../../lib/money";
import { useMoney } from "../../lib/privacy";
import { effectiveOrder, type SortSpec } from "../../lib/sort";
import { useServerSort, useSort, withCount } from "../../lib/useSort";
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
import { incomeOrder, LEDGER_LIMIT, LEDGER_SORT, ledgerSubtitle, UPCOMING_LIMIT, UPCOMING_SORT, upcomingSubtitle } from "./incomeListSort";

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

/**
 * Uma lista de proventos que o servidor ordena e corta (§ 6.5 da spec): a
 * ordem vai no pedido, a lista anterior fica (um tom abaixo) até a nova
 * chegar, e a ordem só é lembrada quando ela chega. `filtered`: o filtro por
 * pagador está ligado; o "Ordenar por" conta as linhas de sem filtro, para não
 * piscar enquanto a pessoa filtra.
 */
function useIncomeList(spec: SortSpec<IncomeEvent>, filters: IncomeFilters, filtered: boolean) {
  const requested = useSort(spec, { count: 0, server: true });
  const query = useIncomeEvents({ ...filters, ...incomeOrder(spec, requested.state) });
  useServerSort(requested, query);
  // A ordem que falha não tira a lista da tela: no quadro da falha, antes de a ordem voltar, fica a última que chegou.
  const [last, setLast] = useState(query.data);
  if (query.data && query.data !== last) setLast(query.data);
  const data = query.data ?? (requested.pending ? last : undefined);
  const [count, setCount] = useState(0);
  if (!filtered && query.data && !query.isPlaceholderData && query.data.length !== count) setCount(query.data.length);
  const order = effectiveOrder(spec, requested.displayed) ?? spec.defaultIs;
  return { sort: withCount(requested, count), query, data, order, busy: query.isPlaceholderData };
}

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

  // O filtro vai ao servidor (os 20 ou 30 daquele pagador, e não os dele entre os de todos).
  const asset = payer?.asset_id ? { asset: payer.asset_id } : {};
  const upcoming = useIncomeList(UPCOMING_SORT, { status: "upcoming", limit: UPCOMING_LIMIT, ...asset }, payer !== null);
  const upcomingShown = upcoming.data ? only(upcoming.data) : undefined;
  const recent = useIncomeList(LEDGER_SORT, { limit: LEDGER_LIMIT, ...asset }, payer !== null);
  const recentShown = recent.data ? only(recent.data) : undefined;
  const estimate = <EstimateCard estimate={summary.estimate} today={summary.today} />;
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
          <Panel
            title="Próximos pagamentos"
            subtitle={upcoming.order && upcomingShown ? upcomingSubtitle(upcoming.order, upcomingShown.length, payer?.label) : undefined}
            className="income-upcoming"
            actions={chip}
          >
            <SortBar sort={upcoming.sort} />
            {upcoming.query.isPending && <Skeleton height={56} radius={16} />}
            {upcoming.query.isError && !upcomingShown && (
              <p className="field__hint" role="alert">
                Não consegui carregar os próximos pagamentos agora.{" "}
                <button type="button" className="link-btn" onClick={() => void upcoming.query.refetch()}>
                  Tentar de novo
                </button>
              </p>
            )}
            {upcomingShown && (
              <div className="income-upcoming__list">
                <ScrollRegion className="income-scroll" label="Próximos pagamentos, lista com rolagem">
                  <UpcomingList
                    events={upcomingShown}
                    tag={unusualIncomeTag}
                    sort={upcoming.sort}
                    busy={upcoming.busy}
                    {...(payer ? { filteredBy: payer.label } : {})}
                  />
                </ScrollRegion>
              </div>
            )}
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
        subtitle={recent.order && recentShown ? ledgerSubtitle(recent.order, recentShown.length, payer?.label) : undefined}
        className="income-ledger-panel"
        actions={chip}
      >
        <div className="income-ledger">
          <SortBar sort={recent.sort} />
          {recent.query.isPending && <Skeleton height={56} radius={16} />}
          {recent.query.isError && !recentShown && (
            <p className="field__hint" role="alert">
              Não consegui carregar os proventos agora.{" "}
              <button type="button" className="link-btn" onClick={() => void recent.query.refetch()}>
                Tentar de novo
              </button>
            </p>
          )}
          {recentShown && (
            <EventList events={recentShown} sort={recent.sort} busy={recent.busy} {...(payer ? { filteredBy: payer.label } : {})} />
          )}
        </div>
      </Panel>
    </>
  );
}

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
