import type { ContributionsOverview } from "../../api/contributionsTypes";
import { CountUp } from "../../components/CountUp";
import { Delta } from "../../components/Delta";
import { StatStrip, type Stat } from "../../components/Layout";
import { Term } from "../../components/Term";
import { isoDay } from "../../lib/dates";
import { formatPercent } from "../../lib/format";
import type { Money } from "../../lib/money";
import { useMoney } from "../../lib/privacy";
import { changePercent, objectivesBridge, performanceBridge, previousReference, regularityLine } from "./contributionsStory";

type StatsProps = {
  overview: ContributionsOverview;
  /** Em "Todas", o nome da carteira do maior aporte. */
  portfolioName: ((id: string) => string | null) | null;
};

const percent = (magnitude: number) => formatPercent(magnitude, 0);

/**
 * O `Delta` de tom neutro: aportar menos que antes não é bom nem ruim (proposta
 * § 4.3). O percentual sai sem casa decimal: abaixo de meio ponto é "no mesmo
 * nível" (nunca "▼ 0% abaixo").
 */
function Change({ overview, current, previous }: Readonly<{ overview: ContributionsOverview; current: number | null; previous: number | null | undefined }>) {
  if (!overview.previous?.covered) return null;
  return <Delta value={changePercent(current, previous)} format={percent} reference={previousReference(overview)} better="none" epsilon={0.5} />;
}

function meanStat(overview: ContributionsOverview, money: Money): Stat {
  const { totals, previous_totals: before } = overview;
  const single = totals.contributions === 1;
  return {
    id: "mean",
    label: "Por aporte, em média",
    tone: "gold",
    value: totals.mean === null ? "—" : <CountUp value={totals.mean} />,
    detail: single ? (
      "1 aporte só"
    ) : (
      <>
        {totals.median !== null && (
          <span className="stat__line">
            <Term id="mediana">mediana</Term> {money.brl(totals.median)}
          </span>
        )}
        <Change overview={overview} current={totals.mean} previous={before?.mean} />
      </>
    ),
    info: "O aportado no período dividido pelo número de aportes (cada dia de compras numa carteira é um aporte). A mediana, ao lado, é o aporte do meio: um aporte grande fora do comum puxa a média, não a mediana.",
  };
}

function monthlyStat(overview: ContributionsOverview, money: Money): Stat {
  const bridge = objectivesBridge(overview.bridges, money);
  return {
    id: "monthly",
    label: "Por mês, em média",
    value: money.brl(overview.totals.monthly_mean),
    detail: "com os meses sem aporte",
    info: (
      <>
        O aportado dividido pelos {overview.totals.months_total} meses do período, contando os meses sem aporte.
        {bridge && <> {bridge}</>}
      </>
    ),
  };
}

function netStat(overview: ContributionsOverview, money: Money): Stat {
  const bridge = performanceBridge(overview.bridges, money);
  const { withdrawn } = overview.totals;
  return {
    id: "net",
    label: "Aporte líquido",
    value: money.brl(overview.totals.net),
    detail: withdrawn > 0 ? `${money.brl(withdrawn)} em retiradas` : "sem retiradas",
    info: (
      <>
        O aportado menos o que voltou de vendas, resgates e amortizações no período.
        {bridge && <> {bridge}</>}
      </>
    ),
  };
}

function largestStat(overview: ContributionsOverview, money: Money, portfolioName: StatsProps["portfolioName"]): Stat {
  const largest = overview.totals.largest;
  const where = largest && portfolioName ? portfolioName(largest.portfolio_id) : null;
  return {
    id: "largest",
    label: "Maior aporte",
    value: largest ? money.brl(largest.value) : "—",
    detail: largest ? [isoDay(largest.date, true), where].filter(Boolean).join(" · ") : undefined,
  };
}

/**
 * Os números da página (proposta § 4.3), numa faixa: um só dourado (Por
 * aporte, em média), a mediana ao lado dele e as comparações com o trecho
 * anterior em tom neutro. Os ⓘ dizem a conta e as pontes com o Desempenho e
 * com os Objetivos, com os números do servidor.
 */
export function ContributionsStats({ overview, portfolioName }: Readonly<StatsProps>) {
  const money = useMoney();
  const { totals, previous_totals: before } = overview;
  const items: Stat[] = [
    meanStat(overview, money),
    monthlyStat(overview, money),
    {
      id: "bought",
      label: "Aportado",
      value: money.brl(totals.bought),
      detail: overview.previous?.covered ? <Change overview={overview} current={totals.bought} previous={before?.bought} /> : undefined,
      info: "A soma das compras do período, com as taxas.",
    },
    netStat(overview, money),
    { id: "count", label: "Aportes", value: String(totals.contributions), detail: regularityLine(totals) },
    largestStat(overview, money, portfolioName),
  ];
  return (
    <section className="contrib-stats" aria-label="Resumo dos aportes">
      <StatStrip items={items} />
    </section>
  );
}
