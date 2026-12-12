import { useId, useMemo, useState, type ReactNode } from "react";
import type { ContributionsOverview } from "../../api/contributionsTypes";
import type { AssetClass } from "../../api/types";
import { LineChart } from "../../components/chart/LineChart";
import { HowToRead } from "../../components/HowToRead";
import { Panel } from "../../components/Layout";
import { Segmented } from "../../components/Segmented";
import { classColor, CLASS_META } from "../../lib/assetClasses";
import { isoMonthLabel } from "../../lib/dates";
import { useMoney } from "../../lib/privacy";
import { useViewChoice } from "../../lib/viewChoice";
import { ContributionBars, type BarReference, type BarSeries } from "./ContributionBars";
import { ROLLING_HOW_TO } from "./contributionsHowTo";
import {
  accumulatedTitle,
  compareOptionText,
  objectiveMonthly,
  periodPhrase,
  rhythmBuckets,
  rhythmTitle,
  rollingInPeriod,
  rollingReading,
  rollingTitle,
  type RhythmBucket,
  type RhythmGrouping,
  type RhythmInterval,
  type NamedReference,
  type ReferenceId,
  type RhythmReference,
  namedReferences,
  referenceName,
} from "./contributionsStory";

type View = "bars" | "accumulated" | "rolling";

const VIEWS = [
  { id: "bars", label: "Barras" },
  { id: "accumulated", label: "Acumulado" },
  { id: "rolling", label: "12 meses móveis" },
] as const;
const VIEW_IDS: readonly View[] = VIEWS.map((v) => v.id);

const INTERVALS = [
  { id: "month", label: "Mês" },
  { id: "year", label: "Ano" },
] as const;

const MEAN = "mean";
const NONE = "none";
/** O "Comparar com": a média do período, nenhum, ou a referência de um objetivo. */
type CompareId = typeof MEAN | typeof NONE | ReferenceId;

/** A escolha pelo valor da opção: a média, nenhum ou uma referência da lista; outro valor volta à média. */
function compareOf(value: string, references: readonly NamedReference[]): CompareId {
  if (value === NONE) return NONE;
  return references.find((r) => r.id === value)?.id ?? MEAN;
}

type RhythmPanelProps = {
  overview: ContributionsOverview;
  /** Em "Todas": o agrupar por carteira e o nome de cada uma. */
  portfolios: { names: (id: string) => string; colorOf: (id: string) => string } | null;
};

/** "Compras por mês, de jan/2026 a nov/2026". */
function subtitleOf(overview: ContributionsOverview, interval: RhythmInterval): string {
  const { from, to } = overview.period;
  const unit = interval === "month" ? "mês" : "ano";
  return `Compras por ${unit} acima do zero e retiradas abaixo, de ${isoMonthLabel(from)} a ${isoMonthLabel(to)}`;
}

function seriesOf(buckets: readonly RhythmBucket[], grouping: RhythmGrouping, portfolios: RhythmPanelProps["portfolios"]): BarSeries[] {
  if (grouping === "total") return [];
  const totals = new Map<string, number>();
  for (const b of buckets) for (const [key, value] of Object.entries(b.parts)) totals.set(key, (totals.get(key) ?? 0) + value);
  return [...totals.entries()]
    .sort((a, b) => b[1] - a[1])
    .map(([key]) =>
      grouping === "class"
        ? { key, label: CLASS_META[key as AssetClass].label, color: classColor(key as AssetClass) }
        : { key, label: portfolios?.names(key) ?? key, color: portfolios?.colorOf(key) ?? "var(--cat-1)" },
    );
}

function referenceOf(compare: CompareId, buckets: readonly RhythmBucket[], references: readonly NamedReference[]): RhythmReference {
  if (compare === NONE || buckets.length === 0) return null;
  const objective = references.find((r) => r.id === compare);
  if (objective) return { kind: "objective", reference: objective };
  return { kind: "mean", monthly: buckets.reduce((s, b) => s + b.bought, 0) / buckets.length };
}

function barReference(reference: RhythmReference, interval: RhythmInterval): BarReference | null {
  if (!reference) return null;
  if (reference.kind === "mean") return { value: reference.monthly, label: interval === "month" ? "Média do período" : "Média por ano" };
  const { kind, name: objective, monthly } = reference.reference;
  // Sem valor por mês, sem linha: o aviso em texto fica no lugar dela.
  if (monthly === null) return null;
  const scale = interval === "month" ? 1 : 12;
  const name = kind === "objective_need" ? `${objective} pede` : `Informado em ${objective}`;
  return { value: monthly * scale, label: name };
}

/** O aviso do objetivo comparado: no lugar da linha (sem valor por mês) ou junto dela (o aporte de hoje já basta). */
function ReferenceNotice({ reference }: Readonly<{ reference: RhythmReference }>) {
  const notice = reference?.kind === "objective" ? reference.reference.notice : null;
  return notice ? <p className="contrib-rhythm__notice">{notice}</p> : null;
}

/**
 * Mês a mês (proposta § 4.4): "quanto por mês, e o ritmo está mudando?". Três
 * visões no "Ver como" (lembradas): Barras, Acumulado e 12 meses móveis; o
 * "Recorte" troca o intervalo, o agrupar e a referência das barras.
 */
export function RhythmPanel({ overview, portfolios }: Readonly<RhythmPanelProps>) {
  const money = useMoney();
  const ids = { view: useId(), cut: useId(), compare: useId(), group: useId() };
  const [view, setView] = useViewChoice<View>("aportes.mes-a-mes", VIEW_IDS, "bars");
  const [bucketSize, setBucketSize] = useState<RhythmInterval>("month");
  const [grouping, setGrouping] = useState<RhythmGrouping>("total");
  const [compare, setCompare] = useState<CompareId>(MEAN);
  const groupings = [
    { id: "total", label: "Total" },
    { id: "class", label: "Classe" },
    ...(portfolios ? [{ id: "portfolio", label: "Carteira" }] : []),
  ] as const;
  const activeGrouping: RhythmGrouping = grouping === "portfolio" && !portfolios ? "total" : grouping;
  const buckets = useMemo(() => rhythmBuckets(overview.months, bucketSize, activeGrouping), [overview.months, bucketSize, activeGrouping]);
  const when = periodPhrase(overview);
  const references = namedReferences(overview.references, (r) => referenceName(r, overview.references, money));
  const compareId = compare === MEAN || compare === NONE || references.some((r) => r.id === compare) ? compare : MEAN;
  const reference = activeGrouping === "total" ? referenceOf(compareId, buckets, references) : null;
  const groupName = (key: string) => (activeGrouping === "class" ? CLASS_META[key as AssetClass].label : (portfolios?.names(key) ?? key));
  const series = seriesOf(buckets, activeGrouping, portfolios);
  const line = objectiveMonthly(reference);
  const reached = new Set(line !== null && bucketSize === "month" ? buckets.filter((b) => !b.partial && b.bought >= line).map((b) => b.key) : []);
  const empty = overview.totals.contributions === 0;

  let title = rhythmTitle(buckets, { reference, grouping: activeGrouping, interval: bucketSize, when, groupName }, money);
  if (view === "accumulated") title = accumulatedTitle(overview.totals, when, money);
  const rolling = rollingInPeriod(overview.rolling_12m, overview.period.from, overview.period.to);
  if (view === "rolling") title = rollingTitle(rolling, money);

  return (
    <Panel
      title={title}
      subtitle={view === "rolling" ? "O aportado nos 12 meses que terminam em cada mês; usa o livro inteiro, para trás do período" : subtitleOf(overview, bucketSize)}
      className="contrib-rhythm"
      info="As compras de cada mês, com as taxas, acima do zero; as vendas, os resgates e as amortizações abaixo. Onde houve retirada, o traço marca o líquido do mês. A média do período conta os meses sem aporte. Os objetivos entram com o que pedem por mês para chegar no prazo (o número de Planejar › Objetivos) ou com o aporte por mês que você informou neles. O objetivo sem valor por mês para desenhar entra com o motivo em texto, no lugar da linha."
      infoLabel="Como ler o Mês a mês"
    >
      <div className="contrib-controls">
        <fieldset aria-labelledby={ids.view} className="contrib-controls__group">
          <span id={ids.view} className="contrib-controls__label">
            Ver como
          </span>
          <Segmented label="Visão do Mês a mês" options={VIEWS} value={view} onChange={setView} className="contrib-segmented" />
        </fieldset>
        {view === "bars" && (
          <fieldset aria-labelledby={ids.cut} className="contrib-controls__group">
            <span id={ids.cut} className="contrib-controls__label">
              Recorte
            </span>
            <div className="contrib-controls__fields">
              <span className="contrib-controls__field">
                <span className="contrib-controls__field-label">Intervalo</span>
                <Segmented label="Intervalo" options={INTERVALS} value={bucketSize} onChange={setBucketSize} className="contrib-segmented" />
              </span>
              <span className="contrib-controls__field">
                <span id={ids.group} className="contrib-controls__field-label">
                  Agrupar por
                </span>
                <Segmented label="Agrupar por" options={groupings} value={activeGrouping} onChange={(next) => setGrouping(next as RhythmGrouping)} className="contrib-segmented" />
              </span>
              {activeGrouping === "total" && (
                <span className="contrib-controls__field">
                  <label htmlFor={ids.compare} className="contrib-controls__field-label">
                    Comparar com
                  </label>
                  <select id={ids.compare} className="text-input contrib-select" value={compareId} onChange={(event) => setCompare(compareOf(event.target.value, references))}>
                    <option value={MEAN}>Média do período</option>
                    {references.map((r) => (
                      <option key={r.id} value={r.id}>
                        {compareOptionText(r)}
                      </option>
                    ))}
                    <option value={NONE}>Nenhum</option>
                  </select>
                </span>
              )}
            </div>
          </fieldset>
        )}
      </div>
      {empty && <p className="field__hint">Nenhum aporte nesse período.</p>}
      {!empty && view === "bars" && (
        <>
          <ReferenceNotice reference={reference} />
          <ContributionBars
            buckets={buckets}
            series={series}
            reference={barReference(reference, bucketSize)}
            reached={reached}
            summary={title}
            caption={`Compras, retiradas e líquido por ${bucketSize === "month" ? "mês" : "ano"}, ${when}`}
          />
          <BarsLegend buckets={buckets} series={series} reference={reference} reached={reached.size > 0} />
        </>
      )}
      {!empty && view === "accumulated" && <Accumulated overview={overview} title={title} />}
      {!empty && view === "rolling" && <Rolling overview={overview} title={title} />}
    </Panel>
  );
}

type LegendProps = { buckets: readonly RhythmBucket[]; series: readonly BarSeries[]; reference: RhythmReference; reached: boolean };

/** A legenda das barras, embaixo: as partes não têm ponta para rótulo direto. */
function BarsLegend({ buckets, series, reference, reached }: Readonly<LegendProps>) {
  const withdrawals = buckets.some((b) => b.withdrawn > 0);
  return (
    <ul className="contrib-legend" aria-label="Legenda">
      {series.length > 0 ? (
        series.map((s) => (
          <LegendItem key={s.key} mark="contrib-legend__swatch" color={s.color}>
            {s.label}
          </LegendItem>
        ))
      ) : (
        <LegendItem mark="contrib-legend__swatch contrib-legend__swatch--bought">Compras</LegendItem>
      )}
      {reached && <LegendItem mark="contrib-legend__swatch contrib-legend__swatch--reached">Chegou ao valor do objetivo</LegendItem>}
      {withdrawals && <LegendItem mark="contrib-legend__swatch contrib-legend__swatch--withdrawn">Retiradas</LegendItem>}
      {withdrawals && series.length === 0 && <LegendItem mark="contrib-legend__tick">Líquido do mês</LegendItem>}
      {reference && hasLine(reference) && <LegendItem mark="contrib-legend__dash">{referenceLegend(reference)}</LegendItem>}
    </ul>
  );
}

/** Um item da legenda: a amostra (só para quem vê; a distância até o nome é do CSS) e o nome. */
function LegendItem({ mark, color, children }: Readonly<{ mark: string; color?: string; children: ReactNode }>) {
  return (
    <li>
      <span className={mark} style={color ? { background: color } : undefined} aria-hidden="true" />
      {children}
    </li>
  );
}

/** A referência desenha linha: a média sempre; o objetivo, só com valor por mês. */
function hasLine(reference: NonNullable<RhythmReference>): boolean {
  return reference.kind === "mean" || reference.reference.monthly !== null;
}

/** O nome da linha tracejada na legenda. */
function referenceLegend(reference: NonNullable<RhythmReference>): string {
  if (reference.kind === "mean") return "Média do período";
  const { name, kind } = reference.reference;
  return kind === "objective_need" ? `O que ${name} pede por mês` : `O aporte por mês informado em ${name}`;
}

/** Acumulado: o aportado (a linha da mensagem, dourada) e o líquido (cinza, tracejado), mês a mês. */
function Accumulated({ overview, title }: Readonly<{ overview: ContributionsOverview; title: string }>) {
  const money = useMoney();
  let bought = 0;
  let net = 0;
  const dates: string[] = [];
  const boughtLine: number[] = [];
  const netLine: number[] = [];
  for (const m of overview.months) {
    bought += m.bought;
    net += m.net;
    dates.push(`${m.month}-01`);
    boughtLine.push(bought);
    netLine.push(net);
  }
  return (
    <LineChart
      dates={dates}
      series={[
        { key: "bought", label: "Aportado", color: "var(--series-focus)", weight: "focus", values: boughtLine },
        { key: "net", label: "Líquido", color: "var(--series-context)", dash: "5 4", weight: "context", values: netLine },
      ]}
      format={money.brl}
      formatTick={money.axis}
      label={`${title}. Aportado e líquido acumulados mês a mês, ${periodPhrase(overview)}.`}
      fromZero
      endLabels
      formatDate={isoMonthLabel}
    />
  );
}

/** 12 meses móveis: o aportado nos 12 meses até cada mês, com o "Como ler". */
function Rolling({ overview, title }: Readonly<{ overview: ContributionsOverview; title: string }>) {
  const money = useMoney();
  const points = rollingInPeriod(overview.rolling_12m, overview.period.from, overview.period.to);
  const first = overview.history[0];
  if (points.length === 0) {
    const when = first ? ` (a partir de ${isoMonthLabel(addYear(first.month))})` : "";
    return <p className="field__hint">A soma de 12 meses aparece quando o livro completa o primeiro ano de compras{when}.</p>;
  }
  return (
    <>
      <LineChart
        dates={points.map((p) => `${p.month}-01`)}
        series={[{ key: "rolling", label: "Aportado em 12 meses", color: "var(--series-focus)", weight: "focus", values: points.map((p) => p.bought) }]}
        format={money.brl}
        formatTick={money.axis}
        label={`${title}. O aportado nos 12 meses até cada mês.`}
        fromZero
        endLabels
        formatDate={isoMonthLabel}
      />
      <HowToRead measures={ROLLING_HOW_TO.measures} scale={ROLLING_HOW_TO.scale} yours={rollingReading(overview.rolling_12m, money) ?? undefined} />
    </>
  );
}

/** `2024-03` → `2025-02`: o mês em que a primeira janela de 12 fecha. */
function addYear(month: string): string {
  const [y, m] = month.split("-").map(Number);
  const index = (y ?? 0) * 12 + (m ?? 1) - 1 + 11;
  return `${Math.floor(index / 12)}-${String((index % 12) + 1).padStart(2, "0")}`;
}
