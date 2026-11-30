import type { NetWorth, NetWorthBridge, PerformancePeriod } from "../../api/performanceTypes";
import { Legend } from "../../components/chart/Legend";
import { LineChart, type ChartSeries } from "../../components/chart/LineChart";
import { Panel, StatStrip, type Stat } from "../../components/Layout";
import { isoDay, spansYears } from "../../lib/dates";
import type { Money } from "../../lib/money";
import { signedMoney } from "../../lib/money";
import { useMoney } from "../../lib/privacy";
import { direction } from "../../lib/story";
import { marketTitle } from "./performanceStory";

/**
 * Patrimônio × aportado: a curva do patrimônio contra o dinheiro aportado
 * acumulado (os fluxos do livro), e a ponte do período — quanto da variação
 * veio de aporte, quanto do mercado, e os proventos que a carteira pagou.
 * Método em docs/desempenho.md ("Patrimônio × aportado").
 *
 * A mensagem é a distância entre as duas linhas (o que o mercado fez), então
 * a escala não força o zero (docs/design.md, "Escala e eixos"): com o zero,
 * as duas linhas se colavam no alto do desenho. O patrimônio é a linha da
 * mensagem (dourado, por cima), o aportado é a base dela (cinza, tracejado), e
 * o nome e o valor de cada uma ficam na ponta.
 */
export function NetWorthPanel({ worth, period }: Readonly<{ worth: NetWorth; period: PerformancePeriod }>) {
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
  const title = marketTitle(worth.summary, period, money);
  return (
    <Panel
      title={title}
      subtitle={`Patrimônio e dinheiro aportado, em reais, de ${isoDay(first, true)} a ${isoDay(last.date, true)}`}
      info={
        <>
          A linha tracejada é o dinheiro que você pôs menos o que tirou (compras com taxas, vendas, resgates). A
          distância até o patrimônio é o que o mercado fez. Os proventos saíram da carteira para você: ficam ao
          lado, e o que você reinvestiu entrou como aporte.
          {last.partial && ` O ponto de hoje (${isoDay(last.date)}) usa o preço do momento; a foto do dia é tirada depois do fechamento.`}
        </>
      }
      infoLabel="Como ler patrimônio × aportado"
      actions={last.partial ? <span className="perf-card__badge">Hoje é parcial</span> : undefined}
      className="worth-card"
    >
      {worth.summary && <StatStrip inset className="worth-bridge" items={bridgeStats(worth.summary, money)} />}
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
    </Panel>
  );
}

/**
 * A ponte do período em números, numa linha de quatro: a base (quando o
 * período não começa do zero), os aportes, o mercado e os proventos. Com o
 * olho fechado, valor e sentido somem.
 */
function bridgeStats(bridge: NetWorthBridge, money: Money): Stat[] {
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
      detail: since ? "no período" : "desde o começo",
      info: "Compras com taxas menos vendas, resgates e amortizações.",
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
