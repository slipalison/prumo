import type { ReactNode } from "react";
import type { ChartMark, ChartSeries } from "../../components/chart/LineChart";
import { LineChart } from "../../components/chart/LineChart";
import { Legend, type LegendItem } from "../../components/chart/Legend";
import { HowToRead } from "../../components/HowToRead";
import { Panel } from "../../components/Layout";
import { Term } from "../../components/Term";
import { signedPercentTick } from "../../lib/chartScale";
import { isoDay, spansYears } from "../../lib/dates";
import { formatSignedPercent } from "../../lib/format";
import { useMoney } from "../../lib/privacy";
import type { Risk } from "../../api/riskTypes";
import { windowLabel } from "./riskFormat";
import { DRAWDOWN_HOW } from "./riskHowTo";
import { drawdownNow, drawdownReading, drawdownSummary, drawdownTitle, lastNumber } from "./riskStory";
import "./riskViews.css";

/** O que o gráfico escreve de cada linha: o nome fica junto dela, na cor da série. */
const LINE = {
  portfolio: { label: "Sua carteira", color: "var(--series-portfolio)" },
  benchmark: { color: "var(--series-ibov)", dash: "7 5" },
} as const;

type Landmark = { key: string; text: string; name: string; detail: string };

/**
 * O "Como ler" com as marcas do desenho: cada "(1)", "(2)" e "(3)" da frase
 * vira a mesma bolinha numerada do gráfico e da lista das datas, e apontar uma
 * delas acende as outras duas (`risk.css`). O leitor de tela ouve a frase
 * como ela é, com os parênteses.
 */
function withMarks(text: string): ReactNode {
  return text.split(/\((\d)\)/).map((part, index) =>
    index % 2 === 1 ? (
      <span key={`mark-${part}`} className="risk-mark-ref" data-mark={part}>
        <span className="sr-only">(</span>
        {part}
        <span className="sr-only">)</span>
      </span>
    ) : (
      part
    ),
  );
}

/** O que o gráfico mede, sob o título, depois do nome da medida ("Queda desde o pico"). */
const MEASURED = ": quanto o valor está abaixo do maior da janela, em %";

/**
 * Queda desde o pico, o gráfico "subaquático": 0% em cima (a carteira no
 * maior valor que já teve na janela) e a distância abaixo dele para baixo. A
 * carteira é a linha da mensagem (dourada, com a área até o zero), e o
 * Ibovespa a referência, em linha fina violeta (no Risco a pergunta é contra
 * ele). A maior queda da carteira leva três marcas numeradas (pico, fundo e
 * volta), escritas com a data embaixo do desenho. É a mesma conta da queda
 * máxima da faixa do topo, data a data (`drawdown_series` do `/risk`).
 */
export function DrawdownPanel({ risk }: Readonly<{ risk: Risk }>) {
  const money = useMoney();
  const points = risk.drawdown_series;
  const title = drawdownTitle(points, risk.window);
  const info =
    "Cada ponto é quanto a cota da carteira (ou o Ibovespa) está abaixo do maior valor que teve desde o começo da janela: 0% é estar no pico. A maior queda, a que vale como número do topo, leva as marcas 1 (pico), 2 (fundo) e 3 (volta ao pico). Retrato do passado, não previsão.";
  const hasLine = points.length > 1 && points.some((p) => p.portfolio !== null || p.benchmark !== null);
  if (!hasLine) {
    return (
      <Panel title={title} info={info} infoLabel="Como se calcula a queda desde o pico">
        <p className="field__hint">
          O gráfico aparece com a carteira ou o Ibovespa com pelo menos {risk.limits.min_returns} pregões na janela.
        </p>
        <HowToRead measures={DRAWDOWN_HOW.measures} scale={DRAWDOWN_HOW.scale} />
      </Panel>
    );
  }

  const indexName = risk.benchmark?.label ?? "Ibovespa";
  const dates = points.map((p) => p.date);
  const own = points.map((p) => p.portfolio);
  const index = points.map((p) => p.benchmark);
  const series: ChartSeries[] = [
    ...(index.some((v) => v !== null)
      ? [{ key: "benchmark", label: indexName, ...LINE.benchmark, weight: "context" as const, values: index }]
      : []),
    ...(own.some((v) => v !== null)
      ? [{ key: "portfolio", ...LINE.portfolio, weight: "focus" as const, area: true, values: own }]
      : []),
  ];

  const worst = risk.portfolio?.drawdown;
  const landmarks: Landmark[] = [];
  const marks: ChartMark[] = [];
  const mark = (key: string, name: string, date: string | null, detail: string) => {
    const at = date === null ? -1 : dates.indexOf(date);
    const value = own[at];
    const text = String(landmarks.length + 1);
    if (at < 0 || value === null || value === undefined) return;
    marks.push({ key, index: at, value, text, color: LINE.portfolio.color });
    landmarks.push({ key, text, name, detail });
  };
  if (worst) {
    mark("peak", "Pico", worst.peak, isoDay(worst.peak, true));
    mark("trough", "Fundo", worst.trough, `${isoDay(worst.trough, true)}, ${formatSignedPercent(worst.depth_percent, 2)}`);
    if (worst.recovered) mark("recovered", "Volta ao pico", worst.recovered, isoDay(worst.recovered, true));
  }

  const now = drawdownNow(points);
  const indexNow = lastNumber(index);
  const withYear = spansYears(dates[0], dates.at(-1));
  const label = `${title}. Queda desde o maior valor da janela, de ${isoDay(dates[0] ?? "", withYear)} a ${isoDay(
    dates.at(-1) ?? "",
    withYear,
  )}: ${[
    now ? `carteira ${formatSignedPercent(now.value, 2)}` : null,
    indexNow === null ? null : `${indexName} ${formatSignedPercent(indexNow, 2)}`,
  ]
    .filter(Boolean)
    .join(", ")}.`;

  // O painel estreito não tem espaço para o rótulo da ponta: a legenda traz os valores.
  const legend: LegendItem[] = series.map((line) => {
    const value = lastNumber(line.values);
    return {
      key: line.key,
      label: line.label,
      color: line.color,
      dash: line.dash,
      ...(value === null ? {} : { value: formatSignedPercent(value, 2) }),
    };
  });

  const summary = drawdownSummary(risk);
  return (
    <Panel
      title={title}
      subtitle={
        <>
          <Term id="drawdown">Queda desde o pico</Term>
          {summary ? `${MEASURED}. ${summary}` : MEASURED}
        </>
      }
      info={info}
      infoLabel="Como se calcula a queda desde o pico"
      className="drawdown-card"
    >
      <LineChart
        dates={dates}
        series={series}
        format={(v) => formatSignedPercent(v, 2)}
        formatTick={signedPercentTick}
        zeroLine
        endLabels
        marks={marks}
        label={label}
      />
      {landmarks.length > 0 && (
        <ol className="risk-marks" aria-label={`A maior queda em ${windowLabel(risk.window)}`}>
          {landmarks.map((item) => (
            <li key={item.key} className="risk-marks__item" data-mark={item.text}>
              <span className="risk-marks__dot" aria-hidden="true">
                {item.text}
              </span>
              <span>{item.name}</span>
              <strong>{item.detail}</strong>
            </li>
          ))}
          {worst && !worst.recovered && (
            <li className="risk-marks__item risk-marks__item--open">Ainda não voltou ao pico</li>
          )}
        </ol>
      )}
      <div className="risk-legend">
        <Legend items={legend} />
      </div>
      <HowToRead
        yours={drawdownReading(risk, money) ?? undefined}
        measures={DRAWDOWN_HOW.measures}
        scale={landmarks.length > 0 ? withMarks(DRAWDOWN_HOW.scale) : DRAWDOWN_HOW.scale}
      />
    </Panel>
  );
}
