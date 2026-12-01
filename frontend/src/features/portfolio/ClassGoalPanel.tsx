import { useState } from "react";
import type { ClassSummary } from "../../api/types";
import { Donut } from "../../components/Donut";
import { Panel } from "../../components/Layout";
import { Segmented, type SegmentedOption } from "../../components/Segmented";
import { CLASS_META, classColor } from "../../lib/assetClasses";
import { cx } from "../../lib/cx";
import { formatPercent, plural } from "../../lib/format";
import { useViewChoice } from "../../lib/viewChoice";
import { GoalDistance } from "./GoalDistance";
import { TermText } from "../../components/TermText";
import { classGaps, classShares, GOAL_SUBTITLE, goalTitle, hasTargets, SHARE_SUBTITLE, shareTitle } from "./portfolioStory";

/** "p.p." ganha a explicação no subtítulo, uma vez, e não em cada distância escrita. */
const PP = [{ word: "p.p.", id: "pp" }] as const;

type ClassView = "bars" | "donut";
const VIEWS: readonly SegmentedOption<ClassView>[] = [
  { id: "bars", label: "Barras" },
  { id: "donut", label: "Rosca" },
];

type ClassGoalPanelProps = {
  classes: ClassSummary[];
  assetCount: number;
  /** `false` em "Todas": sem meta, só a distribuição real (a rosca), sem a troca de visão. */
  withGoals?: boolean;
};

/**
 * A carteira por classe, ao lado das classes: a visão principal é a
 * "Distância da meta" (responde à pergunta da tela); a rosca, com a legenda
 * escrita, é a outra visão do mesmo dado, a um clique no cabeçalho, e a
 * escolha fica lembrada. Cada visão tem o seu título-conclusão.
 */
export function ClassGoalPanel({ classes, assetCount, withGoals = true }: Readonly<ClassGoalPanelProps>) {
  const [chosen, setView] = useViewChoice<ClassView>("carteira.classes", ["bars", "donut"], "bars");
  // A linha da legenda sob o ponteiro destaca a fatia dela na rosca.
  const [active, setActive] = useState<string | null>(null);
  const view = withGoals ? chosen : "donut";
  const shares = classShares(classes);
  const held = classes.filter((c) => c.current_value > 0);
  const heldShares = held.map((c) => `${CLASS_META[c.asset_class].label} ${formatPercent(c.current_percent)}`).join(", ");
  const title =
    view === "bars"
      ? (goalTitle(shares) ?? "Distância da meta")
      : (shareTitle(shares.map((s) => ({ assetClass: s.assetClass, share: s.current }))) ?? "Carteira por classe");

  return (
    <Panel
      className="class-goal"
      title={title}
      subtitle={view === "bars" ? <TermText text={GOAL_SUBTITLE} marks={PP} /> : SHARE_SUBTITLE}
      actions={
        withGoals ? <Segmented label="Ver a carteira por classe como" options={VIEWS} value={view} onChange={setView} /> : undefined
      }
    >
      {view === "bars" &&
        (hasTargets(shares) ? (
          <GoalDistance gaps={classGaps(shares)} />
        ) : (
          <p className="field__hint">
            Sem metas por classe ainda. <a href="#/ajustes/metas">Defina em Metas</a> para ver a distância de cada classe.
          </p>
        ))}
      {view === "donut" && (
        <div className="class-donut__body">
          <Donut
            size={112}
            thickness={13}
            label={`Carteira por classe: ${heldShares}`}
            active={active}
            segments={classes.map((c) => ({
              key: c.asset_class,
              value: c.current_value,
              color: classColor(c.asset_class),
              label: CLASS_META[c.asset_class].label,
            }))}
          >
            <strong className="donut__number donut__number--sm">{assetCount}</strong>
            <span className="donut__caption">{plural(assetCount, ["ativo", "ativos"])}</span>
          </Donut>
          <ul className="sector-legend class-donut__legend" onPointerLeave={() => setActive(null)}>
            {[...held]
              .sort((a, b) => b.current_percent - a.current_percent)
              .map((c) => (
                <li
                  key={c.asset_class}
                  className={cx("sector-legend__item", active === c.asset_class && "is-active")}
                  onPointerEnter={() => setActive(c.asset_class)}
                >
                  <span className="sector-legend__dot" style={{ background: classColor(c.asset_class) }} aria-hidden="true" />
                  <span className="sector-legend__name">{CLASS_META[c.asset_class].label}</span>
                  <span className="sector-legend__value">{formatPercent(c.current_percent)}</span>
                </li>
              ))}
          </ul>
        </div>
      )}
    </Panel>
  );
}
