import { useState } from "react";
import { errorMessage } from "../../api/client";
import { useCompareReturns } from "../../api/compare";
import type { CompareCurve, CompareIndex, ComparePeriod, CompareReturns } from "../../api/compareTypes";
import { Panel } from "../../components/Layout";
import { MagneticButton } from "../../components/MagneticButton";
import { ChartSkeleton } from "../../components/Skeleton";
import { cx } from "../../lib/cx";
import { Swatch } from "../../components/chart/Legend";
import { LineChart, type ChartSeries } from "../../components/chart/LineChart";
import { signedPercentTick } from "../../lib/chartScale";
import { isoDay, spansYears } from "../../lib/dates";
import { formatSignedPercent } from "../../lib/format";
import { returnsSubtitle, returnsTitle } from "./compareStory";
import { CURVE_REASON_TEXT } from "./compareText";

const PERIODS: Array<{ id: ComparePeriod; label: string }> = [
  { id: "1m", label: "1 mês" },
  { id: "3m", label: "3 meses" },
  { id: "6m", label: "6 meses" },
  { id: "ytd", label: "No ano" },
  { id: "12m", label: "12 meses" },
  { id: "3y", label: "3 anos" },
  { id: "5y", label: "5 anos" },
  { id: "max", label: "Máximo" },
];

const INDEXES: Array<{ id: CompareIndex; label: string }> = [
  { id: "cdi", label: "CDI" },
  { id: "ibov", label: "Ibovespa" },
];

type Line = Pick<ChartSeries, "color" | "dash" | "weight">;

/**
 * Os ativos são o assunto da tela (docs/design.md, "Cor"): cada um com a sua
 * cor `--cmp-*`, o próprio tracejado (a cor nunca é a única pista) e o traço
 * da mensagem, na ordem da escolha.
 */
const ASSET_LINES: readonly Line[] = [
  { color: "var(--cmp-1)", weight: "focus" },
  { color: "var(--cmp-2)", dash: "9 3", weight: "focus" },
  { color: "var(--cmp-3)", dash: "4 2", weight: "focus" },
  { color: "var(--cmp-4)", dash: "1.5 2.5", weight: "focus" },
  { color: "var(--cmp-5)", dash: "16 3", weight: "focus" },
];

/** A carteira e o CDI são a referência (a cor de sempre, traço comum); o Ibovespa é contexto, em cinza. */
const OTHER_LINES: Record<string, Line> = {
  portfolio: { color: "var(--series-portfolio)" },
  cdi: { color: "var(--series-cdi)", dash: "7 5" },
  ibov: { color: "var(--series-context)", dash: "12 5 2 5", weight: "context" },
};

const FALLBACK_LINE: Line = { color: "var(--series-context)", weight: "context" };

function lineOf(curve: CompareCurve, assetIndex: number): Line {
  if (curve.kind === "asset") return ASSET_LINES[assetIndex % ASSET_LINES.length] ?? FALLBACK_LINE;
  return OTHER_LINES[curve.key] ?? FALLBACK_LINE;
}

type Chosen = { period: ComparePeriod; totalReturn: boolean; alignStart: boolean; portfolio: boolean; benchmarks: CompareIndex[] };

type ReturnsPanelProps = { keys: readonly string[] };

/**
 * A rentabilidade comparada: cada linha parte de 0% no começo do período.
 * Ativos, a própria carteira e os índices; com ou sem proventos; com o início
 * igualado (desde a data em que todos existem) ou cada um do seu começo. O
 * título é a faixa em que os ativos ficaram e a referência, sem nomear o
 * "melhor"; o nome e o retorno de cada linha ficam na ponta dela.
 */
export function ReturnsPanel({ keys }: Readonly<ReturnsPanelProps>) {
  const [chosen, setChosen] = useState<Chosen>({
    period: "12m",
    totalReturn: false,
    alignStart: false,
    portfolio: true,
    benchmarks: ["cdi", "ibov"],
  });
  const query = useCompareReturns(keys, {
    period: chosen.period,
    totalReturn: chosen.totalReturn,
    alignStart: chosen.alignStart,
    portfolio: chosen.portfolio,
    benchmarks: chosen.benchmarks,
  });
  const set = (patch: Partial<Chosen>) => setChosen((current) => ({ ...current, ...patch }));
  const toggleIndex = (id: CompareIndex) =>
    set({ benchmarks: chosen.benchmarks.includes(id) ? chosen.benchmarks.filter((b) => b !== id) : [...chosen.benchmarks, id] });
  const title = query.data ? returnsTitle(query.data) : "Rentabilidade comparada";

  return (
    <Panel
      title={title}
      subtitle={query.data ? returnsSubtitle(query.data) : undefined}
      className="compare-returns"
      info={
        <>
          Cada linha é o retorno acumulado desde o começo do período, a partir de 0%. Ativo em dólar ou cripto vai para reais pelo câmbio de cada dia. “Com
          proventos” reinveste o provento bruto na data ex (retorno total); “Igualar o início” parte da data em que todos os ativos existem.
        </>
      }
      infoLabel="Como ler a rentabilidade comparada"
    >
      <div className="compare-controls">
        <fieldset className="chips" aria-label="Período">
          {PERIODS.map((p) => (
            <button
              key={p.id}
              type="button"
              className={cx("chip chip--quick", chosen.period === p.id && "is-active")}
              aria-pressed={chosen.period === p.id}
              onClick={() => set({ period: p.id })}
            >
              {p.label}
            </button>
          ))}
        </fieldset>
        <div className="compare-controls__row">
          <label className="switch-row compare-switch">
            <span className="switch-row__label">Com proventos</span>
            <input
              type="checkbox"
              role="switch"
              className="switch"
              checked={chosen.totalReturn}
              onChange={(event) => set({ totalReturn: event.target.checked })}
            />
          </label>
          <label className="switch-row compare-switch">
            <span className="switch-row__label">Igualar o início</span>
            <input
              type="checkbox"
              role="switch"
              className="switch"
              checked={chosen.alignStart}
              onChange={(event) => set({ alignStart: event.target.checked })}
            />
          </label>
          <fieldset className="chips" aria-label="Comparar também com">
            <button
              type="button"
              className={cx("chip", chosen.portfolio && "is-active")}
              aria-pressed={chosen.portfolio}
              onClick={() => set({ portfolio: !chosen.portfolio })}
            >
              Sua carteira
            </button>
            {INDEXES.map((index) => (
              <button
                key={index.id}
                type="button"
                className={cx("chip", chosen.benchmarks.includes(index.id) && "is-active")}
                aria-pressed={chosen.benchmarks.includes(index.id)}
                onClick={() => toggleIndex(index.id)}
              >
                {index.label}
              </button>
            ))}
          </fieldset>
        </div>
      </div>

      {query.isPending && <ChartSkeleton height={260} label="Carregando a rentabilidade" />}
      {query.isError && !query.data && (
        <div role="alert" className="compare__error">
          <p>{errorMessage(query.error)}</p>
          <MagneticButton variant="ghost" magnetic={false} onClick={() => void query.refetch()}>
            Tentar de novo
          </MagneticButton>
        </div>
      )}
      {query.data && <Curves data={query.data} refreshing={query.isFetching} title={title} />}
    </Panel>
  );
}

function Curves({ data, refreshing, title }: Readonly<{ data: CompareReturns; refreshing: boolean; title: string }>) {
  const withYear = spansYears(data.from, data.to);
  let assetIndex = -1;
  const lines = data.series.map((curve) => {
    if (curve.kind === "asset") assetIndex += 1;
    return { curve, ...lineOf(curve, assetIndex) };
  });
  const drawn = lines.filter(({ curve }) => curve.reason === null && curve.starts_on !== null);
  const chartSeries: ChartSeries[] = drawn.map(({ curve, color, dash, weight }) => ({
    key: curve.key,
    label: curve.name,
    color,
    dash,
    weight,
    values: curve.values,
  }));
  const summary = drawn
    .map(({ curve }) => `${curve.name} ${curve.return_percent === null ? "sem dado" : formatSignedPercent(curve.return_percent, 2)}`)
    .join(", ");
  const converted = data.series.some((curve) => curve.converted_to_brl);
  const portfolioOn = data.series.some((curve) => curve.kind === "portfolio" && curve.reason === null);
  const noIncome = data.total_return
    ? data.series.filter((curve) => curve.kind === "asset" && curve.reason === null && !curve.includes_income).map((curve) => curve.name)
    : [];
  // As notas embaixo do gráfico, num parágrafo só; a última diz o que a comparação não diz.
  const notes = [
    converted ? "Ativos em dólar e cripto estão em reais, pelo câmbio de cada dia." : null,
    portfolioOn && !data.total_return ? "A carteira já inclui os proventos que você recebeu: é a cota do Desempenho." : null,
    noIncome.length > 0 ? `Sem histórico de proventos na fonte (contam só o preço): ${noIncome.join(", ")}.` : null,
    "Retorno passado: não prevê o que vem depois nem diz qual ativo escolher.",
  ].filter((note): note is string => note !== null);

  return (
    <div className={cx("compare-curves", refreshing && "is-refreshing")}>
      {data.dates.length > 1 && chartSeries.length > 0 ? (
        <LineChart
          dates={data.dates}
          series={chartSeries}
          format={(value) => formatSignedPercent(value, 2)}
          formatTick={signedPercentTick}
          zeroLine
          endLabels
          label={`${title}. Rentabilidade de ${isoDay(data.from, withYear)} a ${isoDay(data.to, withYear)}: ${summary}.`}
        />
      ) : (
        <p className="data-table__empty">Ainda não há dois fechamentos para desenhar a comparação.</p>
      )}
      {/* O nome e o retorno de cada linha estão na ponta dela. A legenda mostra
          só o que tem nota (linha que falta, linha que começa depois) e, no
          painel estreito, onde os rótulos da ponta saem, todas as linhas. */}
      <ul className="legend compare-legend" aria-label="Linhas do gráfico">
        {lines.map(({ curve, color, dash }) => {
          const late = curve.starts_on !== null && curve.starts_on > data.from;
          return (
            <li key={curve.key} className={cx("legend__item compare-legend__item", (curve.reason !== null || late) && "has-note")}>
              <Swatch color={color} dash={dash} />
              <span>{curve.name}</span>
              {curve.reason ? (
                <span className="field__hint">{CURVE_REASON_TEXT[curve.reason]}</span>
              ) : (
                <>
                  <strong>{curve.return_percent === null ? "—" : formatSignedPercent(curve.return_percent, 2)}</strong>
                  {late && curve.starts_on && <span className="field__hint">começa em {isoDay(curve.starts_on, true)}</span>}
                </>
              )}
            </li>
          );
        })}
      </ul>
      <p className="field__hint compare-curves__notes">{notes.join(" ")}</p>
    </div>
  );
}
