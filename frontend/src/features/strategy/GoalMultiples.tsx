import type { StrategiesResponse, StrategyClassEffect, StrategyEntry } from "../../api/strategyTypes";
import type { AssetClass } from "../../api/types";
import { ClassBar } from "../../components/ClassBar";
import { HowToRead } from "../../components/HowToRead";
import { Panel } from "../../components/Layout";
import { Segmented, type SegmentedOption } from "../../components/Segmented";
import { Term } from "../../components/Term";
import { CLASS_META, classColor } from "../../lib/assetClasses";
import { cx } from "../../lib/cx";
import { formatPercent } from "../../lib/format";
import { useMoney } from "../../lib/privacy";
import { useViewChoice } from "../../lib/viewChoice";
import { gapPhrase, isOnTarget } from "../portfolio/portfolioStory";
import { COPY } from "./strategyCopy";
import { backText, concentrationText, distanceText, goalTitle, goalYours, pathName, turningText, type GoalMoment } from "./strategyStory";

const MOMENTS: readonly GoalMoment[] = ["once", "path"];

/** A régua comum a todos os painéis, por classe: a maior fatia ou meta que aparece em algum caminho. */
function sharedScale(entries: readonly StrategyEntry[], moment: GoalMoment): Map<AssetClass, number> {
  const scale = new Map<AssetClass, number>();
  for (const e of entries) {
    for (const c of moment === "path" ? e.classes_path : e.classes_once) {
      const top = Math.max(c.target_percent, c.percent_before, c.percent_after, 1);
      scale.set(c.asset_class, Math.max(scale.get(c.asset_class) ?? 0, top));
    }
  }
  return new Map([...scale].map(([c, v]) => [c, Math.min(v * 1.25, 100)]));
}

/** "22,0% → 31,4% · meta 25,0% · 6,4 p.p. acima": a fatia antes e depois, contra a meta. */
function ClassRow({ c, scale }: Readonly<{ c: StrategyClassEffect; scale: number }>) {
  const gap = c.percent_after - c.target_percent;
  const moved = Math.abs(c.percent_after - c.percent_before) >= 0.05;
  return (
    <li className="goal-multiple__row">
      <div className="goal-multiple__row-head">
        <span className="goal-multiple__class">
          <span className="dot" style={{ background: classColor(c.asset_class) }} aria-hidden="true" />
          {CLASS_META[c.asset_class].label}
        </span>
        <span className="goal-multiple__figures">
          {formatPercent(c.percent_before)}
          {moved && (
            <>
              {" → "}
              <span className={cx(c.allocated > 0 && "gold")}>{formatPercent(c.percent_after)}</span>
            </>
          )}
          <span className="muted"> · meta {formatPercent(c.target_percent)} · </span>
          <span className={cx("goal-multiple__gap", isOnTarget(gap) && "is-on-target")}>{gapPhrase(gap)}</span>
        </span>
      </div>
      <ClassBar assetClass={c.asset_class} current={c.percent_before} target={c.target_percent} after={c.percent_after} scale={scale} />
    </li>
  );
}

/**
 * 2.2 Na meta da carteira: um painel por caminho, na mesma escala, com as
 * barras por classe (o desenho do Aportar), a virada, o aporte de volta e a
 * concentração. A troca entre "depois de um aporte" e "no fim do caminho" é a
 * outra leitura do mesmo quadro, e fica lembrada.
 */
export function GoalMultiples({ data }: Readonly<{ data: StrategiesResponse }>) {
  const money = useMoney();
  const [moment, setMoment] = useViewChoice<GoalMoment>("estrategias.meta", MOMENTS, "once");
  const options: readonly SegmentedOption<GoalMoment>[] = [
    { id: "once", label: `Depois de um aporte de ${money.brl(data.monthly_contribution)}` },
    { id: "path", label: "No fim do caminho" },
  ];

  if (data.goal_distance === null) {
    return (
      <Panel className="goal-multiples" title="Na meta da carteira">
        <p className="goal-multiples__empty">
          {COPY.goal.noTargets} <a href="#/ajustes/metas">Definir metas</a> em Ajustes › Metas por classe.
        </p>
      </Panel>
    );
  }

  const scale = sharedScale(data.strategies, moment);
  return (
    <Panel
      className="goal-multiples"
      title={goalTitle(data, moment, money) ?? "Na meta da carteira"}
      subtitle={
        <>
          <Term id="distancia-meta">Distância da meta</Term> de cada caminho, com as classes antes e depois, na mesma escala
        </>
      }
      actions={<Segmented label="Ver a meta da carteira" options={options} value={moment} onChange={setMoment} />}
    >
      <ul className="goal-multiples__grid">
        {data.strategies.map((entry) => {
          const effect = moment === "path" ? entry.goal_effect_path : entry.goal_effect_once;
          const classes = (moment === "path" ? entry.classes_path : entry.classes_once).filter(
            (c) => c.target_percent > 0 || c.percent_before > 0 || c.percent_after > 0,
          );
          const name = pathName(entry.params);
          // A virada mede o caminho inteiro (o capital) ou, sem caminho, o aporte da premissa.
          const measured = entry.goal_effect_path ? entry.capital : data.monthly_contribution;
          const turning = turningText(entry, entry.goal_effect_path ?? entry.goal_effect_once, money, measured);
          const concentration = moment === "path" ? concentrationText(entry) : null;
          return (
            <li key={entry.id} className="goal-multiple">
              <h3 className="goal-multiple__title">
                {name}
                {effect && <span className="goal-multiple__verdict"> · {distanceText(effect)}</span>}
              </h3>
              {classes.length > 0 ? (
                <ul className="goal-multiple__bars" aria-label={`Classes: ${name}`}>
                  {classes.map((c) => (
                    <ClassRow key={c.asset_class} c={c} scale={scale.get(c.asset_class) ?? 100} />
                  ))}
                </ul>
              ) : (
                <p className="goal-multiple__line">Sem capital que feche a conta neste caminho: o fim do caminho não tem barras.</p>
              )}
              {turning && <p className="goal-multiple__line">{turning}</p>}
              {effect && <p className="goal-multiple__line">{backText(entry, effect, money, moment)}</p>}
              {concentration && <p className="goal-multiple__line">{concentration}</p>}
            </li>
          );
        })}
      </ul>
      <HowToRead measures={COPY.goal.measures} scale={COPY.goal.scale} yours={goalYours(data.goal_distance, money)} />
    </Panel>
  );
}
