import { useId, useState } from "react";
import type { ContributionHistoryMonth, ContributionsOverview } from "../../api/contributionsTypes";
import { Panel } from "../../components/Layout";
import { Segmented } from "../../components/Segmented";
import { cx } from "../../lib/cx";
import { isoMonthLabel, MONTH_SHORT } from "../../lib/dates";
import { plural } from "../../lib/format";
import { HEAT_LEVELS, heatLevel, heatMoney, monthName } from "../../lib/incomeHistory";
import type { Money } from "../../lib/money";
import { staggerIndex } from "../../lib/motion";
import { useMoney } from "../../lib/privacy";
import { useViewChoice } from "../../lib/viewChoice";
import { useCross } from "../income/useCross";
import { calendarTitle } from "./contributionsStory";

type View = "heatmap" | "table";
type Metric = "value" | "count";

const VIEWS = [
  { id: "heatmap", label: "Mapa de calor" },
  { id: "table", label: "Ano por mês" },
] as const;
const VIEW_IDS: readonly View[] = ["heatmap", "table"];

const METRICS = [
  { id: "value", label: "Valor" },
  { id: "count", label: "Aportes" },
] as const;

/** Um ano do calendário: doze meses (`null` fora do livro) e o total. */
type Year = { year: number; months: Array<ContributionHistoryMonth | null>; total: { bought: number; net: number; contributions: number } };

function yearsOf(history: readonly ContributionHistoryMonth[]): Year[] {
  const years = new Map<number, Year>();
  for (const m of history) {
    const year = Number(m.month.slice(0, 4));
    const entry = years.get(year) ?? { year, months: new Array<ContributionHistoryMonth | null>(12).fill(null), total: { bought: 0, net: 0, contributions: 0 } };
    entry.months[Number(m.month.slice(5, 7)) - 1] = m;
    entry.total.bought += m.bought;
    entry.total.net += m.net;
    entry.total.contributions += m.contributions;
    years.set(year, entry);
  }
  // Do mais recente para o mais antigo, como o mapa da Renda.
  return [...years.values()].sort((a, b) => b.year - a.year);
}

/** O número do mês na métrica: o aportado (ou o líquido, no mês só de retirada) ou a contagem. */
function valueOf(m: ContributionHistoryMonth, metric: Metric): number {
  if (metric === "count") return m.contributions;
  return m.bought > 0 ? m.bought : m.net;
}

function cellText(m: ContributionHistoryMonth | null, metric: Metric, money: Money): string {
  if (!m) return "";
  if (m.contributions === 0 && m.withdrawn === 0) return "–";
  if (metric === "count") return String(m.contributions);
  return heatMoney(valueOf(m, metric), money);
}

function cellDetail(m: ContributionHistoryMonth | null, money: Money): string {
  if (!m) return "fora do livro";
  if (m.contributions === 0 && m.withdrawn === 0) return "sem aporte";
  const parts = [`${m.contributions} ${plural(m.contributions, ["aporte", "aportes"])}`, `aportado ${money.brl(m.bought)}`];
  if (m.withdrawn > 0) parts.push(`retiradas ${money.brl(m.withdrawn)}`, `líquido ${money.brl(m.net)}`);
  return parts.join(", ");
}

type CalendarProps = { overview: ContributionsOverview };

/**
 * Calendário de aportes (proposta § 4.7): "com que regularidade, ano a ano?".
 * Todos os anos (não segue o período; segue os outros filtros), um ano por
 * linha, janeiro a dezembro e o total. O mapa de calor reforça o número com o
 * dourado em cinco passos; o "Ano por mês" traz os mesmos números sem cor.
 */
export function CalendarPanel({ overview }: Readonly<CalendarProps>) {
  const ids = { view: useId(), metric: useId() };
  const [view, setView] = useViewChoice<View>("aportes.calendario", VIEW_IDS, "heatmap");
  const [metric, setMetric] = useState<Metric>("value");
  const history = overview.history;
  const years = yearsOf(history);
  const today = overview.today.slice(0, 7);

  return (
    <Panel
      title={calendarTitle(history)}
      subtitle={`Todos os meses desde ${history[0] ? isoMonthLabel(history[0].month) : "a primeira compra"}, com os filtros; não segue o período`}
      className="contrib-calendar"
      info="Cada célula é um mês: o aportado no mês (ou quantos aportes), e o total do ano na última coluna. No mapa, o dourado fica mais forte quanto mais perto do maior mês; a cor só reforça o número. Mês sem aporte leva um traço; mês só com retirada traz o valor negativo e borda tracejada; o mês de hoje, ainda em curso, leva *."
      infoLabel="Como ler o Calendário"
    >
      <div className="contrib-controls">
        <fieldset aria-labelledby={ids.view} className="contrib-controls__group">
          <span id={ids.view} className="contrib-controls__label">
            Ver como
          </span>
          <Segmented label="Visão do Calendário" options={VIEWS} value={view} onChange={setView} className="contrib-segmented" />
        </fieldset>
        <fieldset aria-labelledby={ids.metric} className="contrib-controls__group">
          <span id={ids.metric} className="contrib-controls__label">
            Métrica
          </span>
          <Segmented label="Métrica do Calendário" options={METRICS} value={metric} onChange={setMetric} className="contrib-segmented" />
        </fieldset>
      </div>
      {years.length === 0 && <p className="field__hint">Nenhum aporte com esses filtros.</p>}
      {years.length > 0 && view === "heatmap" && <Heatmap years={years} metric={metric} today={today} />}
      {years.length > 0 && view === "table" && <YearGrid years={years} metric={metric} />}
    </Panel>
  );
}

const METRIC_CAPTION: Record<Metric, string> = { value: "Aportado em reais", count: "Quantidade de aportes" };

function Heatmap({ years, metric, today }: Readonly<{ years: Year[]; metric: Metric; today: string }>) {
  const money = useMoney();
  const cross = useCross();
  const max = Math.max(...years.flatMap((y) => y.months.map((m) => (m ? valueOf(m, metric) : 0))), 0);
  const cell = (year: number, m: ContributionHistoryMonth | null, index: number) => {
    const level = m && m.contributions > 0 ? heatLevel(valueOf(m, metric), max) : 0;
    const onlyWithdrawal = m !== null && m.contributions === 0 && m.withdrawn > 0;
    const partial = m?.month === today;
    const label = monthName(year, index);
    return (
      <td
        key={index}
        data-label={MONTH_SHORT[index]}
        className={cross.mark(String(year), index, cx("heatmap__cell", "chart-fade", `heat-${level}`, onlyWithdrawal && "is-withdrawal", !m && "is-out"))}
        style={staggerIndex(index)}
        {...cross.cell(String(year), index)}
        title={`${label}: ${cellDetail(m, money)}`}
      >
        <span aria-hidden="true">
          {cellText(m, metric, money)}
          {partial && <span className="heatmap__mark">*</span>}
        </span>
        <span className="sr-only">{`${cellDetail(m, money)}${partial ? ", mês em curso" : ""}`}</span>
      </td>
    );
  };
  return (
    <div className="heatmap contrib-heatmap">
      <table className="heatmap__table" {...cross.table}>
        <caption className="sr-only">{`${METRIC_CAPTION[metric]}, por mês e ano`}</caption>
        <thead>
          <tr>
            <th scope="col">Ano</th>
            {MONTH_SHORT.map((month, index) => (
              <th key={month} scope="col" className={cross.mark(null, index)}>
                {month}
              </th>
            ))}
            <th scope="col" className={cross.mark(null, 12)}>
              Total
            </th>
          </tr>
        </thead>
        <tbody>
          {years.map((y) => (
            <tr key={y.year}>
              <th scope="row" className={cross.mark(String(y.year), null)}>
                {y.year}
              </th>
              {y.months.map((m, index) => cell(y.year, m, index))}
              <td data-label="Total" className={cross.mark(String(y.year), 12, "heatmap__cell heatmap__total")} {...cross.cell(String(y.year), 12)}>
                {metric === "count" ? y.total.contributions : heatMoney(y.total.bought, money)}
                <span className="sr-only">{metric === "count" ? " aportes" : ""}</span>
              </td>
            </tr>
          ))}
        </tbody>
      </table>
      <div className="heatmap__key">
        <span className="heatmap__scale" aria-hidden="true">
          menos
          {Array.from({ length: HEAT_LEVELS }, (_, index) => (
            <span key={index} className={`heatmap__swatch heat-${index + 1}`} />
          ))}
          mais
        </span>
        <span>
          <span className="heatmap__swatch contrib-heatmap__swatch--withdrawal" aria-hidden="true" /> só retirada
        </span>
        <span>* mês em curso</span>
      </div>
    </div>
  );
}

/** "Ano por mês": os mesmos números, sem cor, com o total do ano. Grade de dois eixos: não ordena (proposta § 5). */
function YearGrid({ years, metric }: Readonly<{ years: Year[]; metric: Metric }>) {
  const money = useMoney();
  const text = (m: ContributionHistoryMonth | null) => {
    if (!m) return "";
    if (m.contributions === 0 && m.withdrawn === 0) return "–";
    return metric === "count" ? String(m.contributions) : money.brl(valueOf(m, metric));
  };
  return (
    <div className="income-table-wrap contrib-years">
      <table className="income-table">
        <caption className="sr-only">{`${METRIC_CAPTION[metric]}, por ano e por mês`}</caption>
        <thead>
          <tr>
            <th scope="col">Ano</th>
            {MONTH_SHORT.map((month) => (
              <th key={month} scope="col">
                {month}
              </th>
            ))}
            <th scope="col">Total</th>
          </tr>
        </thead>
        <tbody>
          {years.map((y) => (
            <tr key={y.year}>
              <th scope="row">{y.year}</th>
              {y.months.map((m, index) => (
                <td key={MONTH_SHORT[index]} data-label={MONTH_SHORT[index]} className={m && m.contributions > 0 ? undefined : "is-empty"}>
                  {text(m)}
                </td>
              ))}
              <td className="income-table__total" data-label="Total">
                {metric === "count" ? y.total.contributions : money.brl(y.total.bought)}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}
