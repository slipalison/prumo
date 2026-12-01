import type { Risk } from "../../api/riskTypes";
import { Legend, type LegendItem } from "../../components/chart/Legend";
import { LineChart, type ChartSeries } from "../../components/chart/LineChart";
import { HowToRead } from "../../components/HowToRead";
import { Panel } from "../../components/Layout";
import { tickDigits } from "../../lib/chartScale";
import { isoDay, spansYears } from "../../lib/dates";
import { formatPercent } from "../../lib/format";
import { useMoney } from "../../lib/privacy";
import { formatVolatility, windowLabel } from "./riskFormat";
import { rollingHow } from "./riskHowTo";
import { lastNumber, rollingReading, volatilitySubtitle, volatilityTitle } from "./riskStory";
import { TermIn } from "./TermIn";
import "./riskViews.css";

const LINE = {
  portfolio: { label: "Sua carteira", color: "var(--series-portfolio)" },
  benchmark: { color: "var(--series-ibov)", dash: "7 5" },
} as const;

/**
 * Volatilidade móvel: a oscilação dos últimos 63 pregões (uns três meses),
 * levada para o ano, a cada pregão da janela. A carteira é a linha da
 * mensagem (dourada) e o Ibovespa a referência (violeta, tracejada). O número
 * do topo da tela é a volatilidade da janela inteira; a ponta desta linha é a
 * dos últimos 63 pregões, pela mesma conta (`rolling_volatility` do `/risk`).
 * Série com menos de 63 pregões na janela não tem linha: estado vazio com o
 * motivo.
 */
export function RollingVolatilityPanel({ risk }: Readonly<{ risk: Risk }>) {
  const money = useMoney();
  const days = risk.limits.rolling_days;
  const how = rollingHow(days);
  const points = risk.rolling_volatility;
  const title = volatilityTitle(points, days);
  const info = `Cada ponto é a volatilidade dos ${days} pregões que terminam naquela data (desvio-padrão dos retornos diários × √252), a mesma conta do número do topo, que olha a janela inteira. Por isso a ponta da linha, os últimos ${days} pregões, não é igual ao número do topo. Quando a linha sobe, os últimos meses oscilaram mais que os anteriores; não diz o que vem depois.`;
  const own = points.map((p) => p.portfolio);
  const index = points.map((p) => p.benchmark);
  const hasOwn = own.some((v) => v !== null);
  const hasIndex = index.some((v) => v !== null);
  if (points.length < 2 || (!hasOwn && !hasIndex)) {
    return (
      <Panel title={title} info={info} infoLabel="Como se calcula a volatilidade móvel">
        <p className="field__hint">
          A linha precisa de {days} pregões de série dentro da janela de {windowLabel(risk.window)}: com menos, a
          oscilação do período não mostra como ela mudou.
        </p>
        <HowToRead measures={how.measures} scale={how.scale} />
      </Panel>
    );
  }

  const indexName = risk.benchmark?.label ?? "Ibovespa";
  const dates = points.map((p) => p.date);
  const series: ChartSeries[] = [
    ...(hasIndex
      ? [{ key: "benchmark", label: indexName, ...LINE.benchmark, weight: "context" as const, values: index }]
      : []),
    ...(hasOwn ? [{ key: "portfolio", ...LINE.portfolio, weight: "focus" as const, values: own }] : []),
  ];
  const withYear = spansYears(dates[0], dates.at(-1));
  const values = series
    .map((line) => {
      const value = lastNumber(line.values);
      return value === null ? null : `${line.label} ${formatVolatility(value)}`;
    })
    .filter(Boolean)
    .join(", ");
  const label = `${title}. Volatilidade dos últimos ${days} pregões, levada para o ano, de ${isoDay(dates[0] ?? "", withYear)} a ${isoDay(
    dates.at(-1) ?? "",
    withYear,
  )}: ${values}.`;
  const legend: LegendItem[] = series.map((line) => {
    const value = lastNumber(line.values);
    return {
      key: line.key,
      label: line.label,
      color: line.color,
      dash: line.dash,
      ...(value === null ? {} : { value: formatPercent(value, 1) }),
    };
  });
  return (
    <Panel
      title={title}
      subtitle={<TermIn text={volatilitySubtitle(points, days, indexName)} word={`últimos ${days} pregões`} id="movel" />}
      info={info}
      infoLabel="Como se calcula a volatilidade móvel"
      className="rolling-card"
    >
      <LineChart
        dates={dates}
        series={series}
        format={(v) => formatPercent(v, 1)}
        formatTick={(v, step) => formatPercent(v, Math.min(tickDigits(step), 1))}
        fromZero
        endLabels
        label={label}
      />
      {!hasOwn && (
        <p className="field__hint">
          A carteira ainda não tem {days} pregões de série na janela: só o {indexName} aparece.
        </p>
      )}
      <div className="risk-legend">
        <Legend items={legend} />
      </div>
      <HowToRead
        yours={rollingReading(points, days, risk.limits.trading_days_per_year, money) ?? undefined}
        measures={how.measures}
        scale={how.scale}
      />
    </Panel>
  );
}
