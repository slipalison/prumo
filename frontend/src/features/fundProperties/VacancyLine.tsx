import type { VacancyPoint } from "../../api/fundPropertiesTypes";
import { LineChart, type ChartSeries } from "../../components/chart/LineChart";
import { tickDigits } from "../../lib/chartScale";
import { isoDay, isoMonthLabel } from "../../lib/dates";
import { formatPercent } from "../../lib/format";
import { Dash } from "./Dash";

type VacancyLineProps = {
  points: readonly VacancyPoint[];
  /** O título-conclusão: o resumo do desenho para o leitor de tela começa por ele. */
  title: string;
};

/** Por que o trimestre não tem número: o fundo não tem imóvel para renda, ou declarou todos 100% vagos. */
function missingText(point: VacancyPoint): string {
  return point.vacancy.gap === "implausible" ? "declarado fora do possível (erro de preenchimento)" : "sem imóvel para renda";
}

/**
 * A vacância física do fundo, trimestre a trimestre, numa linha só: a série da
 * mensagem (dourado, por cima) com o nome e o último valor na ponta, a escala
 * partindo do zero (a vacância é uma fração da área). Trimestre sem imóvel para
 * renda fica como lacuna, nunca zero. O valor de cada trimestre está escrito
 * embaixo (no painel estreito o rótulo da ponta não cabe).
 */
export function VacancyLine({ points, title }: Readonly<VacancyLineProps>) {
  const series: ChartSeries[] = [
    {
      key: "vacancy",
      label: "Vacância",
      color: "var(--series-focus)",
      weight: "focus",
      values: points.map((p) => (p.vacancy.value === null ? null : p.vacancy.value * 100)),
    },
  ];
  const summary = points
    .map((p) => `${isoDay(p.reference_date, true)}: ${p.vacancy.value === null ? missingText(p) : formatPercent(p.vacancy.value * 100)}`)
    .join("; ");
  return (
    <>
      <LineChart
        dates={points.map((p) => p.reference_date)}
        series={series}
        format={(value) => formatPercent(value)}
        formatTick={(value, step) => formatPercent(value, Math.min(tickDigits(step), 2))}
        label={`${title}. ${summary}`}
        fromZero
        endLabels
      />
      <ol className="vacancy-values" aria-label="Vacância física do fundo por trimestre">
        {points.map((p) => (
          <li key={p.reference_date} title={p.properties > 0 ? `${p.properties} imóveis na média, em ${isoDay(p.reference_date, true)}` : undefined}>
            <span className="vacancy-values__date">{isoMonthLabel(p.reference_date)}</span>
            <strong>{p.vacancy.value === null ? <Dash reason={missingText(p)} /> : formatPercent(p.vacancy.value * 100)}</strong>
          </li>
        ))}
      </ol>
    </>
  );
}
