import { useId, useMemo, useState } from "react";
import { errorMessage } from "../../api/client";
import { useIncomeHeatmap, useIncomeHistory } from "../../api/incomeHistoryQueries";
import {
  HISTORY_GROUPINGS,
  HISTORY_INTERVALS,
  type AmountKind,
  type DateBasis,
  type HeatYear,
  type HistoryBucket,
  type HistoryGrouping,
  type HistoryInterval,
  type IncomeHistory as History,
} from "../../api/incomeHistoryTypes";
import type { IncomeYear } from "../../api/incomeTypes";
import { Panel } from "../../components/Layout";
import { Segmented } from "../../components/Segmented";
import { Term } from "../../components/Term";
import { ChartSkeleton, Skeleton } from "../../components/Skeleton";
import {
  AMOUNT_LABEL,
  BASIS_LABEL,
  bucketsInPeriod,
  GROUPING_LABEL,
  INTERVAL_LABEL,
  PERIODS,
  seriesOf,
  seriesTotals,
  type HeatMetric,
  type PeriodId,
  type Series,
} from "../../lib/incomeHistory";
import { rollingTwelve } from "../../lib/incomeRolling";
import { useMoney } from "../../lib/privacy";
import { useViewChoice } from "../../lib/viewChoice";
import { HistoryBars } from "./HistoryBars";
import { IncomeHeatmap } from "./IncomeHeatmap";
import { IncomeRolling } from "./IncomeRolling";
import { historyStory, rollingSubtitle, rollingTitle, type HistoryStory } from "./incomeStory";
import { TermText } from "../../components/TermText";
import type { TermMark } from "../../lib/termPieces";
import { YearTable } from "./YearTable";

type View = "bars" | "heatmap" | "table" | "rolling";

/** O segmentado das escolhas do histórico quebra linha quando não cabe (o do cabeçalho, não). */
const SEGMENTED = "income-history__segmented";

/**
 * As visões do histórico, a principal primeiro: as barras respondem "a renda
 * está crescendo?"; o mapa de calor e o "Ano por mês" são o mesmo dado para
 * consultar mês a mês (com cor e DY/YoC, ou só os números); os "12 meses móveis"
 * tiram a sazonalidade e mostram a renda de 12 meses contra a meta.
 */
const VIEWS = [
  { id: "bars", label: "Barras" },
  { id: "heatmap", label: "Mapa de calor" },
  { id: "table", label: "Ano por mês" },
  { id: "rolling", label: "12 meses móveis" },
] as const;
const VIEW_IDS = VIEWS.map((v) => v.id);

const BASES = [
  { id: "payment", label: BASIS_LABEL.payment },
  { id: "record", label: BASIS_LABEL.record },
] as const;

const AMOUNTS = [
  { id: "net", label: AMOUNT_LABEL.net },
  { id: "gross", label: AMOUNT_LABEL.gross },
] as const;

const METRICS = [
  { id: "amount", label: "R$" },
  { id: "dy", label: "DY" },
  { id: "yoc", label: "Yield on cost" },
] as const;

const INTERVAL_IN_CAPTION: Record<HistoryInterval, string> = {
  month: "mês",
  quarter: "trimestre",
  half_year: "semestre",
  year: "ano",
};

/** O período à vista, na frase do subtítulo. */
const PERIOD_PHRASE: Record<PeriodId, string> = {
  "12m": "nos últimos 12 meses",
  "24m": "nos últimos 2 anos",
  "60m": "nos últimos 5 anos",
  all: "desde o primeiro provento",
};

/** O que o mapa de calor mostra, no subtítulo. */
const HEAT_SUBTITLE: Record<HeatMetric, string> = {
  amount: "Em reais",
  dy: "DY do mês (provento ÷ patrimônio médio)",
  yoc: "Yield on cost do mês (provento ÷ custo médio)",
};

/**
 * Os termos do subtítulo: o conjunto e as medidas do mapa. A data com e o
 * líquido × bruto já estão marcados nos rótulos do recorte, logo acima.
 */
const HISTORY_TERMS: readonly TermMark[] = [
  { word: "Proventos", id: "proventos" },
  { word: "DY", id: "dy" },
  { word: "Yield on cost", id: "yoc" },
];

/** O "Ano por mês" é o mapa de calor em reais, sem a cor: os mesmos números, a mesma data e o mesmo valor. */
const yearsOf = (years: HeatYear[]): IncomeYear[] =>
  years.map((y) => ({ year: y.year, months: y.months.map((cell) => cell.amount), total: y.total.amount }));

const dateWord = (basis: DateBasis) => (basis === "payment" ? "data de pagamento" : "data com");
const amountWord = (value: AmountKind) => (value === "net" ? "líquidos" : "brutos");

/** "pela data de pagamento, líquidos": o que as escolhas de cima dizem, para as legendas. */
function contextOf(basis: DateBasis, value: AmountKind): string {
  return `pela ${dateWord(basis)}, ${amountWord(value)}`;
}

type SelectProps<T extends string> = {
  label: string;
  value: T;
  options: readonly T[];
  names: Record<T, string>;
  onChange: (value: T) => void;
};

function Select<T extends string>({ label, value, options, names, onChange }: Readonly<SelectProps<T>>) {
  const id = useId();
  return (
    <span className="income-history__field">
      <label htmlFor={id} className="income-history__label">
        {label}
      </label>
      <select id={id} className="income-history__select" value={value} onChange={(event) => onChange(event.target.value as T)}>
        {options.map((option) => (
          <option key={option} value={option}>
            {names[option]}
          </option>
        ))}
      </select>
    </span>
  );
}

const PERIOD_NAMES = Object.fromEntries(PERIODS.map((p) => [p.id, p.label])) as Record<PeriodId, string>;
const PERIOD_IDS = PERIODS.map((p) => p.id);

/** O que as barras mostram no período escolhido: os intervalos, as séries e a conclusão (`null` sem provento à vista). */
type BarsView = { visible: HistoryBucket[]; series: Series[]; story: HistoryStory | null };

function useBarsView(history: History | undefined, period: PeriodId): BarsView | null {
  const money = useMoney();
  return useMemo(() => {
    if (!history) return null;
    const visible = bucketsInPeriod(history.buckets, history.interval, period, history.today);
    const series = seriesOf(history.groups, visible);
    const sum = visible.reduce((acc, b) => acc + b.received + b.upcoming, 0);
    const story =
      sum > 0
        ? historyStory({ all: history.buckets, visible, series, interval: history.interval, grouping: history.group, today: history.today }, money)
        : null;
    return { visible, series, story };
  }, [history, period, money]);
}

/**
 * O histórico de proventos para explorar: barras por mês, trimestre, semestre
 * ou ano, pela data de pagamento ou pela data com, por classe, segmento ou
 * ativo, líquido ou bruto; e o mapa de calor mês × ano em R$, DY ou yield on
 * cost. A data e o valor valem para as duas vistas.
 *
 * Quatro visões no seletor do cabeçalho, a escolha lembrada: nas barras (a
 * principal) o título é a conclusão (o recebido do último ano contra o do ano
 * anterior, por `historyStory`); o mapa de calor e o "Ano por mês" são tabelas
 * de consulta e levam um rótulo; os "12 meses móveis" têm a própria conclusão
 * (`rollingTitle`) e a meta de renda (`monthlyGoal`, por mês) × 12.
 */
export function IncomeHistory({ monthlyGoal = null }: Readonly<{ monthlyGoal?: number | null }>) {
  const [view, setView] = useViewChoice<View>("renda.historico", VIEW_IDS, "bars");
  const [basis, setBasis] = useState<DateBasis>("payment");
  const [value, setValue] = useState<AmountKind>("net");
  const [bucketSize, setBucketSize] = useState<HistoryInterval>("month");
  const [group, setGroup] = useState<HistoryGrouping>("total");
  const [period, setPeriod] = useState<PeriodId>("24m");
  const [metric, setMetric] = useState<HeatMetric>("amount");
  const ids = { view: useId(), cut: useId() };
  const history = useIncomeHistory({ interval: bucketSize, basis, group, value }, view === "bars");
  const monthly = useIncomeHistory({ interval: "month", basis, group: "total", value }, view === "rolling");
  const heatmap = useIncomeHeatmap({ basis, value }, view === "heatmap" || view === "table");
  const context = contextOf(basis, value);
  const bars = useBarsView(history.data, period);
  const money = useMoney();
  const rolling = useMemo(() => (monthly.data ? rollingTwelve(monthly.data.buckets, monthly.data.today) : null), [monthly.data]);

  let title = "Histórico de proventos";
  let subtitle: string | undefined;
  if (view === "rolling") {
    title = rolling ? rollingTitle(rolling, monthlyGoal, money) : "Renda de 12 meses, mês a mês";
    subtitle = rolling ? rollingSubtitle(rolling, context, monthlyGoal, money) : undefined;
  } else if (view === "heatmap") {
    title = "Proventos por mês e ano";
    subtitle = `${HEAT_SUBTITLE[metric]}, ${context}`;
  } else if (view === "table") {
    title = "Proventos por mês e ano";
    subtitle = `Em reais, ${context}; o total de cada ano na última coluna`;
  } else if (bars?.story && history.data) {
    title = bars.story.title;
    subtitle = `Proventos ${amountWord(value)} por ${INTERVAL_IN_CAPTION[history.data.interval]}, pela ${dateWord(basis)}, ${PERIOD_PHRASE[period]}`;
  }

  return (
    <Panel
      title={title}
      subtitle={subtitle === undefined ? undefined : <TermText text={subtitle} marks={HISTORY_TERMS} />}
      className="income-history"
      info={
        <>
          Pela data de pagamento, o provento entra no mês em que caiu; pela data com, no mês em que o direito foi garantido (o último pregão antes da
          data ex; sem data ex, vale o pagamento). O líquido é o que caiu na conta: sem o IR do JCP (15% até 2025, 17,5% desde 2026) e os 30% retidos
          nos EUA; o bruto é antes disso. Nas barras, o título compara o recebido dos últimos 12 meses (até o mês de hoje; por trimestre, semestre e
          ano, os intervalos fechados do último ano) com o do ano anterior. No mapa, o DY é o provento do mês ÷ o patrimônio médio da carteira no
          mês, e o yield on cost, o provento do mês ÷ o custo médio (o que você pagou). Nos 12 meses móveis, cada ponto soma o recebido no mês e
          nos 11 anteriores (o mesmo cálculo do "Recebido em 12 meses" do topo, repetido a cada mês); o do mês de hoje conta só o que já caiu. A
          linha só começa quando o livro completa a primeira janela de 12 meses, e a meta é a de renda por mês × 12.
        </>
      }
      infoLabel="Como ler o histórico"
    >
      {/* Dois grupos com nome: o que se vê (a visão) e o recorte do dado (data, valor, intervalo, agrupar, período). */}
      <div className="income-history__controls">
        <div role="group" aria-labelledby={ids.view} className="income-history__group">
          <span id={ids.view} className="income-history__group-label">
            Ver como
          </span>
          <Segmented label="Visão do histórico" options={VIEWS} value={view} onChange={setView} className={SEGMENTED} />
        </div>
        <div role="group" aria-labelledby={ids.cut} className="income-history__group">
          <span id={ids.cut} className="income-history__group-label">
            Recorte
          </span>
          <div className="income-history__fields">
            <span className="income-history__field">
              <span className="income-history__label">
                <Term id="data-com">Data</Term>
              </span>
              <Segmented label="Data do provento" options={BASES} value={basis} onChange={setBasis} className={SEGMENTED} />
            </span>
            <span className="income-history__field">
              <span className="income-history__label">
                <Term id="liquido-bruto">Valor</Term>
              </span>
              <Segmented label="Valor" options={AMOUNTS} value={value} onChange={setValue} className={SEGMENTED} />
            </span>
            {view === "bars" && (
              <>
                <Select label="Intervalo" value={bucketSize} options={HISTORY_INTERVALS} names={INTERVAL_LABEL} onChange={setBucketSize} />
                <Select label="Agrupar por" value={group} options={HISTORY_GROUPINGS} names={GROUPING_LABEL} onChange={setGroup} />
                <Select label="Período" value={period} options={PERIOD_IDS} names={PERIOD_NAMES} onChange={setPeriod} />
              </>
            )}
            {view === "heatmap" && (
              <span className="income-history__field">
                <span className="income-history__label">Métrica</span>
                <Segmented label="Métrica do mapa" options={METRICS} value={metric} onChange={setMetric} className={SEGMENTED} />
              </span>
            )}
          </div>
        </div>
      </div>

      {view === "bars" && (
        <>
          {history.isPending && <ChartSkeleton height={220} label="Carregando o histórico de proventos" />}
          {history.isError && <p className="field__hint">Não consegui carregar o histórico: {errorMessage(history.error)}</p>}
          {history.data && bars && <HistoryView history={history.data} bars={bars} period={period} context={context} />}
        </>
      )}
      {view === "rolling" && (
        <>
          {monthly.isPending && <ChartSkeleton height={220} label="Carregando a soma dos 12 meses" />}
          {monthly.isError && <p className="field__hint">Não consegui carregar o histórico: {errorMessage(monthly.error)}</p>}
          {rolling?.length === 0 && (
            <p className="field__hint">O livro ainda não tem 12 meses de proventos: a soma móvel começa quando o primeiro mês completa a janela.</p>
          )}
          {rolling && rolling.length > 0 && <IncomeRolling points={rolling} monthlyGoal={monthlyGoal} title={title} context={context} />}
        </>
      )}
      {(view === "heatmap" || view === "table") && (
        <>
          {heatmap.isPending && <Skeleton height={220} radius={16} />}
          {heatmap.isError && <p className="field__hint">Não consegui carregar os proventos por mês: {errorMessage(heatmap.error)}</p>}
          {heatmap.data?.years.length === 0 && <p className="field__hint">Nenhum provento lançado ainda.</p>}
          {heatmap.data && heatmap.data.years.length > 0 && view === "heatmap" && (
            <IncomeHeatmap years={heatmap.data.years} metric={metric} context={context} />
          )}
          {heatmap.data && heatmap.data.years.length > 0 && view === "table" && (
            <YearTable years={yearsOf(heatmap.data.years)} caption={`Proventos por ano e por mês, em reais, ${context}`} />
          )}
        </>
      )}
    </Panel>
  );
}

type HistoryViewProps = { history: History; bars: BarsView; period: PeriodId; context: string };

function HistoryView({ history, bars, period, context }: Readonly<HistoryViewProps>) {
  const money = useMoney();
  const { visible, series, story } = bars;
  const totals = useMemo(() => seriesTotals(visible, series), [visible, series]);
  const hasUpcoming = visible.some((b) => b.upcoming > 0);
  const sum = visible.reduce((acc, b) => acc + b.received + b.upcoming, 0);

  if (!story) {
    return <p className="field__hint">Nenhum provento nesse período.</p>;
  }
  const caption = `Proventos por ${INTERVAL_IN_CAPTION[history.interval]}, ${context}, ${PERIOD_NAMES[period].toLowerCase()}`;
  const grouped = history.group !== "total";
  return (
    <>
      <HistoryBars buckets={visible} series={series} interval={history.interval} caption={caption} story={story} />
      <ul className="income-legend history-legend" aria-label="Legenda">
        {series.map((s) => (
          <li key={s.key}>
            <span className="income-legend__swatch" style={{ background: s.color }} aria-hidden="true" />
            {grouped ? s.label : "Recebido"}
            {grouped && (
              <>
                {" "}
                <strong className="history-legend__value">{money.brl(totals.get(s.key) ?? 0)}</strong>
              </>
            )}
          </li>
        ))}
        {story.focusLabel && (
          <li>
            <span className="income-legend__swatch income-legend__swatch--focus" aria-hidden="true" /> {story.focusLabel}
          </li>
        )}
        {hasUpcoming && (
          <li>
            <span className="income-legend__swatch income-legend__swatch--upcoming" aria-hidden="true" /> A receber
          </li>
        )}
        <li className="history-legend__total">
          Total <strong className="history-legend__value">{money.brl(sum)}</strong>
        </li>
      </ul>
    </>
  );
}
