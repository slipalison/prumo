import { useMemo, useState } from "react";
import { useAllocationHistory } from "../../api/allocationHistory";
import type { AllocationHistory, AllocationPoint } from "../../api/allocationHistoryTypes";
import type { Asset } from "../../api/types";
import { AssetLink } from "../../components/AssetLink";
import { LineChart, type ChartSeries } from "../../components/chart/LineChart";
import { Panel, StatStrip, type Stat } from "../../components/Layout";
import { Segmented, type SegmentedOption } from "../../components/Segmented";
import { Skeleton } from "../../components/Skeleton";
import { tickDigits } from "../../lib/chartScale";
import { cx } from "../../lib/cx";
import { isoDay, isoMonthLabel } from "../../lib/dates";
import { formatPercent, formatPoints, plural } from "../../lib/format";
import { staggerIndex } from "../../lib/motion";
import { useViewChoice } from "../../lib/viewChoice";
import {
  againstStart,
  concentrationOf,
  concentrationSeries,
  concentrationTimeTitle,
  concentrationTitle,
  holdingsAt,
  holdingsOf,
  monthGrid,
  plainNumber,
  type Concentration,
  type Holding,
} from "./allocationStory";
import { HISTORY_EMPTY, HISTORY_PERIOD_IDS, HISTORY_PERIODS } from "./historyPeriod";
import "./history.css";

type ConcentrationView = "today" | "time";
const VIEWS: readonly SegmentedOption<ConcentrationView>[] = [
  { id: "today", label: "Hoje" },
  { id: "time", label: "No tempo" },
];
const VIEW_IDS: readonly ConcentrationView[] = ["today", "time"];

const NO_POINTS: AllocationPoint[] = [];

/** A chave da fatia "outros N" no destaque. */
const REST = "rest";

/** Quantos ativos a barra nomeia; o resto vira "outros N". */
const NAMED = 5;

const INFO =
  "O número de ativos de mesmo peso é 1 ÷ a soma dos pesos ao quadrado: com quatro ativos iguais dá 4; com um ativo dominando, chega perto de 1. É um retrato da concentração, não um limite (o limite por ativo é uma regra sua, na Análise). No tempo, vem das fotos do fim de cada mês, com a classe e o nome de hoje.";

/** O tom de cada fatia: o maior em destaque, os outros em cinza que clareia, "outros" listrado. */
const tone = (index: number) => `hist-stack__tone--${Math.min(index, NAMED - 1)}`;

/**
 * A barra empilhada da carteira inteira: os maiores com nome (na lista embaixo)
 * e o resto junto. As fatias crescem da esquerda em cascata; apontar um nome na
 * lista destaca a fatia dele e as outras recuam, e tocar nele abre o ativo.
 */
function Stack({ holdings }: Readonly<{ holdings: readonly Holding[] }>) {
  const [active, setActive] = useState<string | null>(null);
  const named = holdings.slice(0, NAMED);
  const rest = holdings.slice(NAMED);
  const restPercent = rest.reduce((sum, h) => sum + h.percent, 0);
  const namedSummary = named.map((h) => `${h.name} ${formatPercent(h.percent)}`).join(", ");
  const restSummary = rest.length > 0 ? `, outros ${rest.length} ${formatPercent(restPercent)}` : "";
  const summary = namedSummary + restSummary;
  return (
    <>
      <div className="hist-stack chart-marks" role="img" aria-label={`Peso de cada ativo na carteira: ${summary}`}>
        {named.map((h, index) => (
          <span
            key={h.id}
            className={cx("hist-stack__seg chart-grow-x chart-mark", tone(index), active === h.id && "is-active")}
            style={{ width: `${h.percent}%`, ...staggerIndex(index) }}
          />
        ))}
        {rest.length > 0 && (
          <span
            className={cx("hist-stack__seg hist-stack__tone--rest chart-grow-x chart-mark", active === REST && "is-active")}
            style={{ width: `${restPercent}%`, ...staggerIndex(named.length) }}
          />
        )}
      </div>
      <ol className="hist-stack__legend" aria-label="Os maiores ativos" onPointerLeave={() => setActive(null)}>
        {named.map((h, index) => (
          <li
            key={h.id}
            className={cx("hist-stack__item asset-link-row", index === 0 && "is-focus", active === h.id && "is-active")}
            onPointerEnter={() => setActive(h.id)}
          >
            <span className={cx("hist-stack__swatch", tone(index))} aria-hidden="true" />
            <span className="hist-stack__name">{h.asset ? <AssetLink asset={h.asset} /> : h.name}</span>
            <strong className="hist-stack__value">{formatPercent(h.percent)}</strong>
          </li>
        ))}
        {rest.length > 0 && (
          <li className={cx("hist-stack__item", active === REST && "is-active")} onPointerEnter={() => setActive(REST)}>
            <span className="hist-stack__swatch hist-stack__tone--rest" aria-hidden="true" />
            <span className="hist-stack__name">
              Outros {rest.length} {plural(rest.length, ["ativo", "ativos"])}
            </span>
            <strong className="hist-stack__value">{formatPercent(restPercent)}</strong>
          </li>
        )}
      </ol>
    </>
  );
}

/** O número efetivo, a maior posição e os cinco maiores de hoje, com o que eram no começo do histórico. */
function stats(holdings: readonly Holding[], now: Concentration, before: { value: Concentration; date: string } | null): Stat[] {
  const since = before ? isoMonthLabel(before.date) : "";
  const top = holdings[0];
  const fiveLargest = holdings.slice(0, NAMED).reduce((sum, h) => sum + h.percent, 0);
  return [
    {
      id: "effective",
      label: "Ativos de mesmo peso",
      value: plainNumber(now.effective),
      detail: before
        ? againstStart(now.effective, before.value.effective, plainNumber, since, "o mesmo")
        : `de ${now.count} ${plural(now.count, ["ativo", "ativos"])}`,
      info: "1 ÷ a soma dos pesos ao quadrado: quantos ativos de mesmo peso dariam esta concentração.",
    },
    {
      id: "largest",
      label: "Maior posição",
      value: formatPercent(now.largest),
      detail: before ? againstStart(now.largest, before.value.largest, (m) => formatPoints(m), since, "a mesma") : top?.name,
    },
    { id: "five", label: "Os cinco maiores", value: formatPercent(fiveLargest), detail: "da carteira" },
  ];
}

/** O começo do histórico: o primeiro mês com concentração medida. */
function firstMeasured(history: AllocationHistory | undefined): { value: Concentration; date: string } | null {
  if (!history) return null;
  const grid = monthGrid(history.points);
  const series = concentrationSeries(grid);
  const index = series.findIndex((c) => c !== null);
  const value = series[index];
  // Um mês só não é comparação: o que eram precisa de dois fins de mês.
  return value && series.filter((c) => c !== null).length >= 2 ? { value, date: grid.dates[index] ?? "" } : null;
}

function Today({ assets, history }: Readonly<{ assets: readonly Asset[]; history: AllocationHistory | undefined }>) {
  const holdings = useMemo(() => holdingsOf(assets), [assets]);
  const now = concentrationOf(holdings.map((h) => h.percent));
  if (!now) {
    return <p className="field__hint">Sem ativo com valor ainda: a concentração aparece quando houver posição.</p>;
  }
  return (
    <>
      <Stack holdings={holdings} />
      <StatStrip inset items={stats(holdings, now, firstMeasured(history))} />
    </>
  );
}

/** Os dois desenhos no tempo: unidades diferentes (ativos e %), então cada um na própria escala. */
function Time({ history }: Readonly<{ history: AllocationHistory }>) {
  const grid = useMemo(() => monthGrid(history.points), [history.points]);
  const series = useMemo(() => concentrationSeries(grid), [grid]);
  const last = history.points.at(-1);
  const lastStats = series.findLast((c): c is Concentration => c !== null) ?? null;
  const name = last ? (holdingsAt(last, history.assets)[0]?.name ?? "") : "";
  const effective: ChartSeries[] = [
    {
      key: "effective",
      label: "Ativos de mesmo peso",
      color: "var(--series-focus)",
      weight: "focus",
      values: series.map((c) => c?.effective ?? null),
    },
  ];
  const largest: ChartSeries[] = [
    {
      key: "largest",
      label: "Maior posição",
      color: "var(--series-context)",
      values: series.map((c) => c?.largest ?? null),
    },
  ];
  const first = grid.dates[0] ?? "";
  const end = grid.dates.at(-1) ?? "";
  const largestName = name ? ` (${name})` : "";
  return (
    <div className="hist-pair">
      <figure className="hist-figure">
        <figcaption className="hist-figure__caption">Ativos de mesmo peso</figcaption>
        <LineChart
          dates={grid.dates}
          series={effective}
          format={plainNumber}
          formatTick={(v, step) => formatPercent(v, tickDigits(step)).replace("%", "")}
          endLabels
          label={`Ativos de mesmo peso de ${isoDay(first, true)} a ${isoDay(end, true)}: ${lastStats ? plainNumber(lastStats.effective) : "sem dado"} no último mês.`}
        />
      </figure>
      <figure className="hist-figure">
        <figcaption className="hist-figure__caption">Maior posição, % da carteira</figcaption>
        <LineChart
          dates={grid.dates}
          series={largest}
          format={(v) => formatPercent(v)}
          formatTick={(v, step) => formatPercent(v, tickDigits(step))}
          endLabels
          label={`Maior posição de ${isoDay(first, true)} a ${isoDay(end, true)}: ${lastStats ? formatPercent(lastStats.largest) : "sem dado"}${largestName} no último mês.`}
        />
      </figure>
    </div>
  );
}

/**
 * "Concentração": a carteira está concentrada em poucos ativos, e isso está
 * melhorando ou piorando? Hoje: uma barra empilhada com os cinco maiores
 * nomeados e o resto junto, e o número efetivo de ativos (1 ÷ Σ peso²) com a
 * maior posição, cada um contra o começo do histórico. No tempo: duas linhas
 * (o número efetivo e a maior posição), uma por unidade. Informa; o limite por
 * ativo é regra da pessoa, na Análise.
 */
export function ConcentrationPanel({ assets }: Readonly<{ assets: readonly Asset[] }>) {
  const [view, setView] = useViewChoice<ConcentrationView>("carteira.concentracao", VIEW_IDS, "today");
  const [period, setPeriod] = useViewChoice("carteira.historico-periodo", HISTORY_PERIOD_IDS, "12m");
  const query = useAllocationHistory(period);
  const history = query.data;
  const points = history?.points ?? NO_POINTS;
  const grid = useMemo(() => monthGrid(points), [points]);
  const series = useMemo(() => concentrationSeries(grid), [grid]);
  const enough = points.length >= 2;

  let title = "Concentração da carteira";
  let subtitle = "Peso de cada ativo na carteira; o número de ativos de mesmo peso é 1 ÷ a soma dos pesos ao quadrado";
  if (view === "today") {
    title = concentrationTitle(holdingsOf(assets)) ?? title;
  } else if (enough) {
    title = concentrationTimeTitle(series, grid.dates);
    subtitle = `No último dia com foto de cada mês, até ${isoDay(points.at(-1)?.date ?? "", true)}; a classe e o nome de cada ativo são os de hoje`;
  }

  let body;
  if (view === "today") {
    body = <Today assets={assets} history={history} />;
  } else if (query.isPending) {
    body = <Skeleton height={180} radius={16} />;
  } else if (query.isError) {
    body = <p className="field__hint">Não consegui carregar o histórico agora.</p>;
  } else if (!enough || !history) {
    body = <p className="field__hint">{HISTORY_EMPTY}</p>;
  } else {
    body = <Time history={history} />;
  }

  return (
    <Panel
      className="hist-panel"
      title={title}
      subtitle={subtitle}
      info={INFO}
      infoLabel="Sobre a concentração"
      actions={
        <>
          {view === "time" && <Segmented label="Período do histórico" options={HISTORY_PERIODS} value={period} onChange={setPeriod} />}
          <Segmented label="Ver a concentração" options={VIEWS} value={view} onChange={setView} />
        </>
      }
    >
      {body}
    </Panel>
  );
}
