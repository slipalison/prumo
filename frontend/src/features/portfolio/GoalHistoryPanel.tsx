import { useMemo } from "react";
import { useAllocationHistory } from "../../api/allocationHistory";
import type { AllocationPoint } from "../../api/allocationHistoryTypes";
import { LineChart, type ChartSeries } from "../../components/chart/LineChart";
import { Panel } from "../../components/Layout";
import { Segmented, type SegmentedOption } from "../../components/Segmented";
import { Skeleton } from "../../components/Skeleton";
import { CLASS_META, classColor } from "../../lib/assetClasses";
import { niceScale, tickDigits } from "../../lib/chartScale";
import { isoDay } from "../../lib/dates";
import { formatPercent } from "../../lib/format";
import { staggerIndex } from "../../lib/motion";
import { useViewChoice } from "../../lib/viewChoice";
import {
  classesWithoutTarget,
  classesWithTarget,
  classSeries,
  distanceSeries,
  distanceTitle,
  hasHistory,
  monthGrid,
  summedDistance,
  sumTitle,
  targetsNote,
  type MonthGrid,
} from "./allocationStory";
import { HISTORY_EMPTY, HISTORY_PERIOD_IDS, HISTORY_PERIODS } from "./historyPeriod";
import { gapPhrase, points as pointsText } from "./portfolioStory";
import "./history.css";

type DistanceView = "classes" | "sum";
const VIEWS: readonly SegmentedOption<DistanceView>[] = [
  { id: "classes", label: "Por classe" },
  { id: "sum", label: "Soma" },
];
const VIEW_IDS: readonly DistanceView[] = ["classes", "sum"];

const NO_POINTS: AllocationPoint[] = [];

const INFO =
  "A fatia de cada classe na carteira no último dia com foto de cada mês, contra a meta que valia naquele mês. O Prumo guarda o histórico das metas a partir do dia em que passou a guardar; antes disso, cada mês é comparado com a meta de hoje. A classe de cada ativo é a de hoje (a foto do dia não guarda a classe). Mês sem foto fica em branco, sem ponto inventado. A soma é Σ |fatia − meta| ÷ 2: quanto da carteira teria de mudar de lugar para todas as classes chegarem na meta.";

/** Os pequenos múltiplos: uma linha por classe com meta, todas na mesma escala. */
function Multiples({ points, grid }: Readonly<{ points: readonly AllocationPoint[]; grid: MonthGrid }>) {
  const first = points[0];
  const last = points.at(-1);
  const distances = last ? classesWithTarget(last) : [];
  const series = distances.map((d) => ({ distance: d, ...classSeries(grid, d.assetClass) }));
  // Uma escala só para todas: o olho compara a altura das linhas entre as classes.
  const scale = niceScale(
    series.flatMap((s) => [...s.percent, ...s.target]).filter((v): v is number => v !== null),
    { includeZero: true },
  );
  const withoutTarget = last ? classesWithoutTarget(last) : [];
  if (!first || !last) return null;
  return (
    <>
      <ul className="hist-multiples" aria-label="Fatia de cada classe com meta, mês a mês">
        {series.map(({ distance, percent, target }, index) => {
          const name = CLASS_META[distance.assetClass].label;
          const lines: ChartSeries[] = [
            { key: "target", label: "Meta", color: "var(--chart-reference)", dash: "6 5", weight: "context", values: target },
            {
              key: "share",
              label: name,
              color: classColor(distance.assetClass),
              weight: index === 0 ? "focus" : "normal",
              values: percent,
            },
          ];
          const before = percent.find((v) => v !== null) ?? 0;
          return (
            // Os pequenos múltiplos entram em cascata contida (30 ms cada, com teto), e cada linha se desenha.
            <li key={distance.assetClass} className={`hist-multiple m-enter${index === 0 ? " is-focus" : ""}`} style={staggerIndex(index)}>
              <header className="hist-multiple__head">
                <span className="hist-multiple__name">
                  <span className="dot" style={{ ["--class-color" as string]: classColor(distance.assetClass) }} aria-hidden="true" />
                  {name}
                </span>
                <strong className="hist-multiple__now">{formatPercent(distance.percent)}</strong>
              </header>
              <p className="hist-multiple__meta">meta {formatPercent(distance.target)}</p>
              <div className="hist-multiple__chart">
                <LineChart
                  dates={grid.dates}
                  series={lines}
                  format={(v) => formatPercent(v)}
                  formatTick={(v, step) => formatPercent(v, tickDigits(step))}
                  scale={scale}
                  label={`${name}: ${formatPercent(before)} em ${isoDay(first.date, true)} e ${formatPercent(distance.percent)} em ${isoDay(last.date, true)}; meta ${formatPercent(distance.target)}, ${gapPhrase(distance.gap)}.`}
                />
              </div>
              <p className="hist-multiple__gap">{gapPhrase(distance.gap)}</p>
            </li>
          );
        })}
      </ul>
      {withoutTarget.length > 0 && (
        <p className="field__hint">
          Sem meta, fora dos gráficos: {withoutTarget.map((c) => `${CLASS_META[c.assetClass].label} (${formatPercent(c.percent)})`).join(", ")}.
        </p>
      )}
    </>
  );
}

/** A soma das distâncias, uma linha só. */
function Sum({ points, grid }: Readonly<{ points: readonly AllocationPoint[]; grid: MonthGrid }>) {
  const last = points.at(-1);
  if (!last) return null;
  const series: ChartSeries[] = [
    { key: "sum", label: "Distância somada", color: "var(--series-focus)", weight: "focus", values: distanceSeries(grid) },
  ];
  return (
    <LineChart
      dates={grid.dates}
      series={series}
      format={(v) => pointsText(v)}
      formatTick={(v, step) => formatPercent(v, tickDigits(step)).replace("%", "")}
      fromZero
      endLabels
      label={`${sumTitle(points)}. No último mês: ${pointsText(summedDistance(last))}.`}
    />
  );
}

/**
 * "Distância da meta ao longo do tempo": os aportes estão aproximando a
 * carteira das metas? A visão principal são pequenos múltiplos, um por classe
 * com meta, na mesma escala (a fatia na cor da classe, a meta tracejada); a
 * outra é a soma das distâncias, uma linha só. O período e a visão ficam no
 * cabeçalho, com a escolha lembrada. Método em docs/painel.md.
 */
export function GoalHistoryPanel() {
  const [period, setPeriod] = useViewChoice("carteira.historico-periodo", HISTORY_PERIOD_IDS, "12m");
  const [view, setView] = useViewChoice<DistanceView>("carteira.distancia-tempo", VIEW_IDS, "classes");
  const query = useAllocationHistory(period);
  const points = query.data?.points ?? NO_POINTS;
  const grid = useMemo(() => monthGrid(points), [points]);
  const first = points[0];
  const last = points.at(-1);
  const ready = hasHistory(points) && last !== undefined && first !== undefined;
  // Em "Todas" com várias carteiras não há meta: a distância fica em cada carteira.
  const noTargets = query.data?.has_targets === false;
  const hasTarget = ready && !noTargets && classesWithTarget(last).length > 0;

  let title = "Distância da meta ao longo do tempo";
  if (ready && hasTarget) title = view === "classes" ? distanceTitle(points) : sumTitle(points);
  const note = ready ? targetsNote(query.data?.targets_recorded_from ?? null, first.date, last.date) : "";
  const measure =
    view === "classes"
      ? "Fatia de cada classe no fim de cada mês, em % da carteira"
      : "Quanto da carteira teria de mudar de lugar para chegar nas metas, em p.p.";
  const subtitle = ready ? `${measure}, até ${isoDay(last.date, true)}, ${note}` : measure;

  return (
    <Panel
      className="hist-panel"
      title={title}
      subtitle={subtitle}
      info={INFO}
      infoLabel="Sobre a distância da meta ao longo do tempo"
      actions={
        <>
          <Segmented label="Período do histórico" options={HISTORY_PERIODS} value={period} onChange={setPeriod} />
          <Segmented label="Ver a distância como" options={VIEWS} value={view} onChange={setView} />
        </>
      }
    >
      <HistoryBody
        isPending={query.isPending}
        isError={query.isError}
        ready={ready}
        hasTarget={hasTarget}
        noTargets={noTargets}
        view={view}
        points={points}
        grid={grid}
      />
    </Panel>
  );
}

type HistoryBodyProps = {
  isPending: boolean;
  isError: boolean;
  ready: boolean;
  hasTarget: boolean;
  /** A resposta diz que este alcance não tem meta ("Todas"). */
  noTargets: boolean;
  view: DistanceView;
  points: readonly AllocationPoint[];
  grid: MonthGrid;
};

/** O que o painel mostra: a espera, o erro, o aviso de falta de dado ou de meta, ou a visão escolhida. */
function HistoryBody({ isPending, isError, ready, hasTarget, noTargets, view, points, grid }: Readonly<HistoryBodyProps>) {
  if (isPending) return <Skeleton height={180} radius={16} />;
  if (isError) return <p className="field__hint">Não consegui carregar o histórico agora.</p>;
  if (!ready) return <p className="field__hint">{HISTORY_EMPTY}</p>;
  if (noTargets) {
    return <p className="field__hint">Em Todas não há meta: cada carteira tem as suas. Abra uma carteira para ver a distância dela.</p>;
  }
  if (!hasTarget) {
    return (
      <p className="field__hint">
        Sem metas por classe ainda. <a href="#/ajustes/metas">Defina em Metas</a> para ver a distância ao longo do tempo.
      </p>
    );
  }
  return view === "classes" ? <Multiples points={points} grid={grid} /> : <Sum points={points} grid={grid} />;
}
