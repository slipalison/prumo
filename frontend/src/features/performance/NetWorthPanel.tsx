import { useId, type ReactNode } from "react";
import type { NetWorth, NetWorthBridge, NetWorthPoint, PerformancePeriod } from "../../api/performanceTypes";
import { Legend } from "../../components/chart/Legend";
import { LineChart, type ChartSeries } from "../../components/chart/LineChart";
import { CountUp } from "../../components/CountUp";
import { Panel, StatStrip, type Stat } from "../../components/Layout";
import { Segmented } from "../../components/Segmented";
import { isoDay, spansYears } from "../../lib/dates";
import type { Money } from "../../lib/money";
import { signedMoney } from "../../lib/money";
import { useMoney } from "../../lib/privacy";
import { direction } from "../../lib/story";
import { useViewChoice } from "../../lib/viewChoice";
import { bridgeMonths } from "./bridgeMonths";
import { MonthlyBridgeChart } from "./MonthlyBridgeChart";
import { bridgeLabel, bridgeTitle, marketTitle } from "./performanceStory";
import { contributionsLink } from "../contributions/contributionsAddress";

type View = "lines" | "months";

/** O painel no `useViewChoice`: Linhas (a principal) ou Mês a mês. */
const WORTH_VIEW = "desempenho.patrimonio";

const VIEWS: ReadonlyArray<{ id: View; label: string }> = [
  { id: "lines", label: "Linhas" },
  { id: "months", label: "Mês a mês" },
];

/**
 * Patrimônio × aportado: a curva do patrimônio contra o dinheiro aportado
 * acumulado (os fluxos do livro), e a ponte do período — quanto da variação
 * veio de aporte, quanto do mercado, e os proventos que a carteira pagou.
 * Método em docs/desempenho.md ("Patrimônio × aportado").
 *
 * Os números ficam junto do gráfico que os desenha, em dois grupos com nome:
 * "Hoje" (patrimônio, aplicado, ganho e proventos: a ponta das duas linhas) e
 * a ponte do período do chip ("Em 12 meses": base, aportes, mercado,
 * proventos).
 *
 * A mensagem é a distância entre as duas linhas (o que o mercado fez), então
 * a escala não força o zero (docs/design.md, "Escala e eixos"): com o zero,
 * as duas linhas se colavam no alto do desenho. O patrimônio é a linha da
 * mensagem (dourado, por cima), o aportado é a base dela (cinza, tracejado), e
 * o nome e o valor de cada uma ficam na ponta.
 */
export function NetWorthPanel({ worth, period }: Readonly<{ worth: NetWorth; period: PerformancePeriod }>) {
  const money = useMoney();
  const [view, setView] = useViewChoice<View>(WORTH_VIEW, ["lines", "months"], "lines");
  const last = worth.points.at(-1);
  if (!last) return null;
  const first = worth.points[0]?.date ?? last.date;
  const months = view === "months" ? bridgeMonths(worth) : [];
  const title = view === "months" ? bridgeTitle(months, worth.summary, period, money) : marketTitle(worth.summary, period, money);
  const range = `de ${isoDay(first, true)} a ${isoDay(last.date, true)}`;
  const today = last.partial
    ? ` O ponto de hoje (${isoDay(last.date)}) usa o preço do momento; a foto do dia é tirada depois do fechamento.`
    : "";
  return (
    <Panel
      title={title}
      subtitle={
        view === "months"
          ? `Variação do patrimônio em cada mês: aporte, mercado e proventos, em reais, ${range}`
          : `Patrimônio e dinheiro aportado, em reais, ${range}`
      }
      info={
        view === "months" ? (
          <>
            Cada barra é um mês: o aporte (o que você pôs menos o que tirou), o mercado (o que o preço fez com o
            dinheiro) e os proventos (que saíram da carteira para você), do último fechamento do mês anterior ao último
            do mês. O que é negativo vai para baixo do zero; o traço liga a soma de cada mês. O primeiro e o último mês
            podem estar pela metade: o balão diz os dias. Os meses somam a ponte do período, acima.
            {today}
          </>
        ) : (
          <>
            A linha tracejada é o dinheiro que você pôs menos o que tirou (compras com taxas, vendas, resgates). A
            distância até o patrimônio é o que o mercado fez. Os proventos saíram da carteira para você: ficam ao
            lado, e o que você reinvestiu entrou como aporte.
            {today}
          </>
        )
      }
      infoLabel={view === "months" ? "Como ler o mês a mês" : "Como ler patrimônio × aportado"}
      actions={
        <div className="worth-card__actions">
          {last.partial && <span className="perf-card__badge">Hoje é parcial</span>}
          <Segmented label="Visão do patrimônio" options={VIEWS} value={view} onChange={setView} />
        </div>
      }
      className="worth-card"
    >
      <div className="worth-numbers">
        <StatGroup label="Hoje">
          <StatStrip inset className="worth-bridge" items={todayStats(last, money)} />
        </StatGroup>
        {worth.summary && (
          <StatGroup label={bridgeLabel(worth.summary, period)}>
            <StatStrip inset className="worth-bridge" items={bridgeStats(worth.summary, period, money)} />
          </StatGroup>
        )}
      </div>
      {view === "months" ? (
        <MonthlyBridgeChart months={months} title={title} />
      ) : (
        <WorthLines worth={worth} title={title} />
      )}
    </Panel>
  );
}

/** As duas linhas: o patrimônio (a mensagem) e o aportado (a base dela), com o nome e o valor na ponta. */
function WorthLines({ worth, title }: Readonly<{ worth: NetWorth; title: string }>) {
  const money = useMoney();
  const last = worth.points.at(-1);
  if (!last) return null;
  const first = worth.points[0]?.date ?? last.date;
  const withYear = spansYears(first, last.date);
  const series: ChartSeries[] = [
    {
      key: "invested",
      label: "Aportado",
      color: "var(--series-context)",
      dash: "6 5",
      values: worth.points.map((p) => p.invested),
    },
    {
      key: "market_value",
      label: "Patrimônio",
      color: "var(--series-portfolio)",
      weight: "focus",
      values: worth.points.map((p) => p.market_value),
    },
  ];
  return (
    <>
      <LineChart
        dates={worth.points.map((p) => p.date)}
        series={series}
        format={money.compact}
        formatTick={money.axis}
        endLabels
        label={`${title}. Patrimônio de ${isoDay(first, withYear)} a ${isoDay(last.date, withYear)}: ${money.brl(
          last.market_value,
        )}, com ${money.brl(last.invested)} aportados.`}
      />
      {/* Painel estreito: os rótulos da ponta saem do desenho, e a legenda traz o nome e o valor. */}
      <div className="worth-legend">
        <Legend
          items={[...series].reverse().map((s) => ({
            key: s.key,
            label: s.label,
            color: s.color,
            dash: s.dash,
            value: money.compact(s.key === "invested" ? last.invested : last.market_value),
          }))}
        />
      </div>
    </>
  );
}

/** Um grupo de números com nome ("Hoje", "Em 12 meses"): o nome diz de quando eles são, uma vez, em vez de cada número repetir. */
function StatGroup({ label, children }: Readonly<{ label: string; children: ReactNode }>) {
  const id = useId();
  return (
    <div className="stat-group" role="group" aria-labelledby={id}>
      <p id={id} className="eyebrow stat-group__label">
        {label}
      </p>
      {children}
    </div>
  );
}

/** O sinal do ganho em R$: `+` na alta, `−` na baixa e nada no zero. */
function gainSign(gain: number): string {
  if (gain > 0) return "+";
  if (gain < 0) return "−";
  return "";
}

/**
 * Onde a carteira está hoje (a ponta das duas linhas do gráfico): patrimônio,
 * aplicado, ganho e proventos, desde o começo. Com o olho fechado, todo R$ sai
 * pela máscara e o sinal do ganho também, para não dizer o sentido.
 */
function todayStats(last: NetWorthPoint, money: Money): Stat[] {
  return [
    { id: "worth", label: "Patrimônio", value: <CountUp value={last.market_value} />, tone: "gold" },
    {
      id: "invested",
      label: "Aplicado",
      value: money.brl(last.invested),
      info: "O dinheiro que você pôs menos o que tirou, desde o começo: é a ponta da linha tracejada do gráfico.",
    },
    {
      id: "gain",
      label: "Ganho",
      value: `${money.hidden ? "" : gainSign(last.gain)}${money.brl(Math.abs(last.gain))}`,
      info: "O ganho é o do preço, desde o começo; os proventos recebidos ficam ao lado e entram na rentabilidade.",
      ...(money.hidden || direction(last.gain) === "flat" ? {} : { tone: direction(last.gain) as "up" | "down" }),
    },
    {
      id: "income",
      label: "Proventos",
      value: money.brl(last.income),
      info: "Tudo o que a carteira já pagou a você, desde o começo. Saiu da carteira: não está no patrimônio.",
    },
  ];
}

/**
 * A ponte do período em números, numa linha de quatro: a base (quando o
 * período não começa do zero), os aportes, o mercado e os proventos. Com o
 * olho fechado, valor e sentido somem.
 */
function bridgeStats(bridge: NetWorthBridge, period: PerformancePeriod, money: Money): Stat[] {
  const tone = (value: number): Pick<Stat, "tone"> =>
    money.hidden || direction(value) === "flat" ? {} : { tone: direction(value) as "up" | "down" };
  const since = bridge.from ? isoDay(bridge.from, true) : null;
  const items: Stat[] = [];
  if (since) {
    items.push({ id: "base", label: "Na base", value: money.brl(bridge.start_value), detail: since });
  }
  items.push(
    {
      id: "contributions",
      label: since ? "Aportes" : "Aportado",
      value: signedMoney(money, bridge.contributions),
      // O atalho leva o período junto: Carteira › Aportes abre no mesmo trecho, com cada aporte.
      detail: (
        <>
          {since ? "no período" : "desde o começo"} ·{" "}
          <a href={contributionsLink.period(period)}>
            ver em Aportes
          </a>
        </>
      ),
      info: "Compras com taxas menos vendas, resgates e amortizações. Aqui o saldo inicial e as transferências entram pelo preço do dia; em Carteira › Aportes, cada aporte, sem eles.",
    },
    {
      id: "market",
      label: "Mercado",
      value: signedMoney(money, bridge.market),
      detail: since ? "no período" : "desde o começo",
      info: "O que o preço fez com o dinheiro: o patrimônio menos a base e os aportes. É a distância entre as duas linhas do gráfico.",
      ...tone(bridge.market),
    },
    {
      id: "income",
      label: "Proventos",
      value: money.brl(bridge.income),
      detail: since ? "no período" : "desde o começo",
      info: "Dinheiro que a carteira pagou a você. Não está no patrimônio; o que você reinvestiu está nos aportes.",
    },
  );
  return items;
}
