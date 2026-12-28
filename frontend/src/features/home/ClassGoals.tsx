import type { ReactNode } from "react";
import type { ClassSummary } from "../../api/types";
import { useIsAllScope } from "../../app/portfolioScope";
import { ClassBar } from "../../components/ClassBar";
import { Panel } from "../../components/Layout";
import { TermText } from "../../components/TermText";
import { CLASS_META } from "../../lib/assetClasses";
import { formatPercent } from "../../lib/format";
import { staggerIndex } from "../../lib/motion";
import { classGaps, classShares, gapPhrase, goalTitle, hasTargets, SHARE_SUBTITLE, shareTitle, type ClassGap } from "../portfolio/portfolioStory";
import { PortfolioChoices } from "../portfolios/AllScope";
import { ALL_GOALS, GOALS_SUBTITLE, NO_GOALS } from "./homeStory";
import { PartLink } from "./PartLink";

export const GOALS_ID = "metas";

const PP = [{ word: "p.p.", id: "pp" }] as const;

/** A folga depois da maior barra: o fio da meta mais alta não encosta na borda. */
const SCALE_ROOM = 1.06;

type ClassLineProps = { row: ClassGap; scale: number; withGoal: boolean };

/** Uma classe: a fatia de hoje, a meta com o fio na barra e a distância em palavras. */
function ClassLine({ row, scale, withGoal }: Readonly<ClassLineProps>) {
  return (
    <li className="home-goal">
      <span className="home-goal__name">{CLASS_META[row.assetClass].label}</span>
      <span className="home-goal__figures">
        <strong>{formatPercent(row.current)}</strong>
        {withGoal && ` de ${formatPercent(row.target)}`}
      </span>
      {/* O texto em volta diz o mesmo: a barra é só desenho. */}
      <div className="home-goal__bar" aria-hidden="true">
        <ClassBar assetClass={row.assetClass} current={row.current} target={withGoal ? row.target : 0} scale={scale} />
      </div>
      {withGoal && <span className="home-goal__gap">{gapPhrase(row.gap)}</span>}
    </li>
  );
}

/**
 * "A divisão está como eu quis?": a fatia de cada classe contra a meta, na cor
 * da classe e com o fio da meta no meio da barra. Acima ou abaixo não tem cor de
 * bom ou ruim: quem diz é a palavra. Em "Todas" e sem metas, só a divisão.
 */
export function ClassGoals({ classes, index }: Readonly<{ classes: readonly ClassSummary[]; index: number }>) {
  const all = useIsAllScope();
  const shares = classShares(classes);
  const withGoal = !all && hasTargets(shares);
  const gaps = classGaps(shares);
  const rows = withGoal ? gaps : gaps.filter((row) => row.current > 0).sort((a, b) => b.current - a.current);
  const scale = Math.min(Math.max(1, ...rows.flatMap((row) => (withGoal ? [row.current, row.target] : [row.current]))) * SCALE_ROOM, 100);
  const share = shareTitle(shares.map((row) => ({ assetClass: row.assetClass, share: row.current })));
  let intro: ReactNode = null;
  if (all) {
    intro = (
      <div className="home-block__text">
        <p>{ALL_GOALS}</p>
        <PortfolioChoices label={(name) => `Abrir ${name}`} />
      </div>
    );
  } else if (!withGoal) {
    intro = (
      <p className="home-block__text">
        {NO_GOALS} <PartLink href="#/ajustes/metas">Definir as metas</PartLink>
      </p>
    );
  }
  return (
    <Panel
      id={GOALS_ID}
      tabIndex={-1}
      className="home-block jump-target m-enter"
      style={staggerIndex(index)}
      eyebrow="Metas por classe"
      title={(withGoal ? goalTitle(shares) : share) ?? "A carteira por classe"}
      titleAs="h2"
      subtitle={withGoal ? <TermText text={GOALS_SUBTITLE} marks={PP} /> : SHARE_SUBTITLE}
    >
      <ul className="home-goals" aria-label={withGoal ? "Cada classe contra a meta" : "A parte de cada classe"}>
        {rows.map((row) => (
          <ClassLine key={row.assetClass} row={row} scale={scale} withGoal={withGoal} />
        ))}
      </ul>
      {intro}
      <div className="home-block__foot">
        <PartLink href="#/carteira">Ver na Carteira</PartLink>
        {withGoal && <PartLink href="#/ajustes/metas">Ajustar as metas</PartLink>}
      </div>
    </Panel>
  );
}
