import { useReducedMotion } from "motion/react";
import { useCallback, useEffect, useRef, useState } from "react";
import { hasDistance, type GoalEffect, type PlanGoalEffect, type StrategyParams } from "../../api/strategyTypes";
import type { PlanClass } from "../../api/types";
import { ClassBar } from "../../components/ClassBar";
import { Donut } from "../../components/Donut";
import { Panel } from "../../components/Layout";
import { Segmented, type SegmentedOption } from "../../components/Segmented";
import { CLASS_META, classColor } from "../../lib/assetClasses";
import { cx } from "../../lib/cx";
import { formatPercent } from "../../lib/format";
import type { Money } from "../../lib/money";
import { useMoney } from "../../lib/privacy";
import { useViewChoice } from "../../lib/viewChoice";
import { TermText } from "../../components/TermText";
import { Term } from "../../components/Term";
import { backLine, directedLine, formatDistance, planGoalTitle } from "../strategy/strategyStory";
import {
  gapPhrase,
  GOAL_SUBTITLE,
  goalTitle,
  isOnTarget,
  PLAN_SUBTITLE,
  planTitle,
  SHARE_SUBTITLE,
  shareTitle,
} from "../portfolio/portfolioStory";

/** O que o painel precisa de cada classe: o plano entrega isso, e a carteira de hoje também. */
export type BalanceClass = Pick<PlanClass, "asset_class" | "target_percent" | "percent_before" | "percent_after" | "allocated">;

type BalancePanelProps = {
  classes: BalanceClass[];
  totalBefore: number;
  totalAfter: number;
  /**
   * `today`: antes de calcular, só como a carteira está (sem "depois"). `plan`:
   * com o plano, as barras mostram o antes e o pedaço que o aporte soma; a
   * rosca nasce no "antes" e escorrega para o "depois".
   */
  mode: "today" | "plan";
  /** O plano na tela: um plano novo escorrega de novo do "antes" para o "depois". */
  planKey?: unknown;
  /**
   * A distância da meta antes e depois (`goal_effect` do plano): com ela, o
   * título vira a distância em qualquer caminho, e o corpo ganha a linha do
   * caminho e a do aporte de volta (telas-f1 § 3.2).
   */
  goalEffect?: PlanGoalEffect | null;
  strategy?: StrategyParams | null;
};

type BalanceView = "bars" | "donut";
const VIEWS: readonly SegmentedOption<BalanceView>[] = [
  { id: "bars", label: "Barras" },
  { id: "donut", label: "Rosca" },
];

type Moment = "before" | "after";
const MOMENTS: readonly SegmentedOption<Moment>[] = [
  { id: "before", label: "Antes" },
  { id: "after", label: "Depois" },
];

const INFO_PLAN =
  "Cada barra é uma classe. O traço com o peso marca a meta; o trecho dourado é o que este aporte soma. A distância escrita é a de depois do aporte; até 0,5 p.p. conta como na meta.";
const INFO_TODAY =
  "Cada barra é uma classe. O traço com o peso marca a meta; até 0,5 p.p. de distância conta como na meta. Calcule um aporte para ver como ela fica depois.";

/** Quando a rosca vale: sem plano não há "quando" a dizer. */
function whenText(planned: boolean, showAfter: boolean): string {
  if (!planned) return "";
  return showAfter ? "depois do aporte" : "hoje";
}

/** O que o gráfico mede, sob o título, na visão escolhida. */
function subtitleOf(view: BalanceView, planned: boolean): string {
  if (view === "donut") return SHARE_SUBTITLE;
  return planned ? PLAN_SUBTITLE : GOAL_SUBTITLE;
}

/** A distância que o painel mostra: a de hoje, ou a de depois do aporte. */
const shareOf = (c: BalanceClass, planned: boolean) => (planned ? c.percent_after : c.percent_before);

/** Uma linha por classe: o nome, "23,3% → 24,4% · meta 30,0%", a distância e a barra com o pedaço do aporte. */
function ClassBars({ classes, planned }: Readonly<{ classes: BalanceClass[]; planned: boolean }>) {
  // Da mais longe para a mais perto da meta (depois do aporte, com o plano), como na Carteira.
  const ordered = [...classes].sort(
    (a, b) => Math.abs(shareOf(b, planned) - b.target_percent) - Math.abs(shareOf(a, planned) - a.target_percent),
  );
  return (
    <ul className="plan__bars">
      {ordered.map((c) => {
        const gap = shareOf(c, planned) - c.target_percent;
        return (
          <li key={c.asset_class} className="plan__bar">
            <div className="plan__bar-head">
              <span className="plan__bar-label">
                <span className="dot" style={{ background: classColor(c.asset_class) }} aria-hidden="true" />
                {CLASS_META[c.asset_class].label}
              </span>
              <span className="plan__bar-figures">
                <span className="plan__bar-numbers">
                  {formatPercent(c.percent_before)}
                  {/* A fatia muda também em quem não recebe: o aporte aumenta o
                      total. Dourado só onde entra dinheiro. */}
                  {planned && Math.abs(c.percent_after - c.percent_before) >= 0.05 && (
                    <>
                      {" → "}
                      <span className={cx(c.allocated > 0 && "gold")}>{formatPercent(c.percent_after)}</span>
                    </>
                  )}
                  <span className="muted plan__bar-meta"> · meta {formatPercent(c.target_percent)}</span>
                </span>
                <span className={cx("plan__bar-gap", isOnTarget(gap) && "is-on-target")}>{gapPhrase(gap)}</span>
              </span>
            </div>
            <ClassBar
              assetClass={c.asset_class}
              current={c.percent_before}
              target={c.target_percent}
              after={planned ? c.percent_after : undefined}
            />
          </li>
        );
      })}
    </ul>
  );
}

/** O título das classes: com o plano, o que o aporte faz; antes, a carteira de hoje contra a meta. */
function classTitleOf(shown: readonly BalanceClass[], planned: boolean): string | null {
  if (planned) {
    return planTitle(shown.map((c) => ({ assetClass: c.asset_class, target: c.target_percent, before: c.percent_before, after: c.percent_after })));
  }
  return goalTitle(shown.map((c) => ({ assetClass: c.asset_class, current: c.percent_before, target: c.target_percent })));
}

/**
 * O título das barras e a primeira linha do corpo. Sem metas por classe o
 * servidor manda a distância `null`: fica o título das classes.
 */
function barsTextOf(shown: readonly BalanceClass[], planned: boolean, goalEffect: PlanGoalEffect | null, strategy: StrategyParams | null, money: Money) {
  const classTitle = classTitleOf(shown, planned);
  if (!planned || !hasDistance(goalEffect)) return { effect: null, barsTitle: classTitle, firstLine: null };
  return { effect: goalEffect, barsTitle: planGoalTitle(goalEffect), firstLine: firstLineOf(goalEffect, strategy, shown, classTitle, money) };
}

/**
 * A primeira linha do corpo com o plano: no direcionado, como as escolhidas se
 * movem e a virada; no balanceado, a frase das classes.
 */
function firstLineOf(effect: GoalEffect, strategy: StrategyParams | null, shown: readonly BalanceClass[], classTitle: string | null, money: Money): string | null {
  if (strategy && strategy.kind !== "balanced") return directedLine(strategy, shown, effect, money);
  return classTitle && `${classTitle}.`;
}

/** A distância de hoje (a "Soma" do painel da Carteira): só antes do cálculo e com metas por classe. */
function todayDistanceOf(shown: readonly BalanceClass[], planned: boolean): number | null {
  if (planned || !shown.some((c) => c.target_percent > 0)) return null;
  return shown.reduce((sum, c) => sum + Math.abs(c.percent_before - c.target_percent), 0) / 2;
}

type BalanceLinesProps = {
  /** O efeito do plano na meta (com metas por classe), ou `null` antes do cálculo. */
  effect: GoalEffect | null;
  /** A distância de hoje, antes do cálculo e com metas; senão `null`. */
  todayDistance: number | null;
  firstLine: string | null;
};

/** As linhas do corpo: a distância de hoje, ou a frase do plano e o aporte de volta à meta. */
function BalanceLines({ effect, todayDistance, firstLine }: Readonly<BalanceLinesProps>) {
  const money = useMoney();
  if (!effect && todayDistance === null) return null;
  return (
    <div className="plan-balance__lines">
      {todayDistance !== null && (
        <p>
          <Term id="distancia-meta">Distância da meta</Term>: {formatDistance(todayDistance)}
        </p>
      )}
      {firstLine && <p>{firstLine}</p>}
      {effect && (
        <p>
          <Term id="aporte-de-volta">Aporte de volta à meta</Term>: {backLine(effect, money)}
        </p>
      )}
    </div>
  );
}

/**
 * A carteira por classe, ao lado do campo do valor (docs/layout.md, 7.1). A
 * visão principal são as barras com a meta e a distância escrita: antes do
 * cálculo, a carteira de hoje ("Renda Fixa está 34,8 p.p. acima da meta");
 * com o plano, o que o aporte faz ("O aporte aproxima 4 classes da meta;
 * Renda Fixa segue 32,4 p.p. acima"), com o pedaço dourado do aporte e o antes
 * no começo da barra. A rosca, com a alternância Antes/Depois, é a outra visão
 * do mesmo dado, no seletor do cabeçalho (a escolha fica lembrada).
 */
export function BalancePanel({ classes, totalBefore, totalAfter, mode, planKey, goalEffect = null, strategy = null }: Readonly<BalancePanelProps>) {
  const money = useMoney();
  const reduce = useReducedMotion();
  const planned = mode === "plan";
  const [view, setView] = useViewChoice<BalanceView>("aportar.classes", ["bars", "donut"], "bars");
  const [moment, setMoment] = useState<Moment>(planned && reduce ? "after" : "before");
  const slide = useRef<number | undefined>(undefined);

  // Na rosca, o plano nasce no "antes" e escorrega para o "depois" sozinho.
  useEffect(() => {
    if (!planned || reduce) return undefined;
    const timer = window.setTimeout(() => setMoment("after"), 400);
    slide.current = timer;
    return () => window.clearTimeout(timer);
  }, [planned, reduce, planKey]);

  // A escolha da pessoa vence o escorregão: tocar no Antes ou no Depois cancela o que falta dele.
  const chooseMoment = useCallback((next: Moment) => {
    window.clearTimeout(slide.current);
    setMoment(next);
  }, []);

  const shown = classes.filter((c) => c.target_percent > 0 || c.percent_before > 0 || c.percent_after > 0);
  if (shown.length === 0) return null;

  const showAfter = planned && moment === "after";
  const { effect, barsTitle, firstLine } = barsTextOf(shown, planned, goalEffect, strategy, money);
  const donutTitle = shareTitle(
    shown.map((c) => ({ assetClass: c.asset_class, share: showAfter ? c.percent_after : c.percent_before })),
    whenText(planned, showAfter),
  );
  const fallback = planned ? "A carteira depois do aporte" : "A carteira hoje";

  return (
    <Panel
      className="plan-balance"
      title={(view === "bars" ? barsTitle : donutTitle) ?? fallback}
      subtitle={<TermText text={subtitleOf(view, planned)} marks={[{ word: "p.p.", id: "pp" }]} />}
      infoLabel="Como ler a carteira"
      info={planned ? INFO_PLAN : INFO_TODAY}
      actions={<Segmented label="Ver a carteira por classe como" options={VIEWS} value={view} onChange={setView} />}
    >
      <BalanceLines effect={effect} todayDistance={todayDistanceOf(shown, planned)} firstLine={firstLine} />
      {view === "bars" ? (
        <ClassBars classes={shown} planned={planned} />
      ) : (
        <BalanceDonut
          classes={classes}
          shown={shown}
          label={donutTitle ?? fallback}
          total={showAfter ? totalAfter : totalBefore}
          showAfter={showAfter}
          moment={planned ? { value: moment, onChange: chooseMoment } : null}
        />
      )}
    </Panel>
  );
}

type BalanceDonutProps = {
  classes: BalanceClass[];
  shown: BalanceClass[];
  label: string;
  total: number;
  showAfter: boolean;
  /** A alternância Antes/Depois; `null` sem plano (só há "hoje"). */
  moment: { value: Moment; onChange: (moment: Moment) => void } | null;
};

/** A rosca com a lista ao lado, no "antes" ou no "depois" do aporte. */
function BalanceDonut({ classes, shown, label, total, showAfter, moment }: Readonly<BalanceDonutProps>) {
  const money = useMoney();
  return (
    <div className="plan-balance__body">
      <Donut
        size={132}
        thickness={12}
        label={label}
        segments={classes.map((c) => ({
          key: c.asset_class,
          value: showAfter ? c.percent_after : c.percent_before,
          color: classColor(c.asset_class),
          label: CLASS_META[c.asset_class].label,
        }))}
      >
        <span className="donut__caption">{showAfter ? "depois" : "hoje"}</span>
        <strong className="donut__number donut__number--sm">{money.compact(total)}</strong>
      </Donut>
      <div className="plan-balance__side">
        {moment && <Segmented label="Comparar" options={MOMENTS} value={moment.value} onChange={moment.onChange} className="plan-balance__moment" />}
        <ul className="sector-legend plan-balance__legend">
          {[...shown]
            .sort((a, b) => shareOf(b, showAfter) - shareOf(a, showAfter))
            .map((c) => (
              <li key={c.asset_class} className="sector-legend__item">
                <span className="sector-legend__dot" style={{ background: classColor(c.asset_class) }} aria-hidden="true" />
                <span className="sector-legend__name">{CLASS_META[c.asset_class].label}</span>
                <span className="sector-legend__value">{formatPercent(shareOf(c, showAfter))}</span>
              </li>
            ))}
        </ul>
      </div>
    </div>
  );
}
