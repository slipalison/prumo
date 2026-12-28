import { useBenchmarkObjectives } from "../../api/benchmarkQueries";
import type { BenchmarkObjective } from "../../api/benchmarkTypes";
import { useObjectives } from "../../api/objectivesQueries";
import type { Objective } from "../../api/objectivesTypes";
import { Panel } from "../../components/Layout";
import { PartError } from "../../components/PartError";
import { Skeleton } from "../../components/Skeleton";
import { cx } from "../../lib/cx";
import { staggerIndex } from "../../lib/motion";
import { objectiveName } from "../../lib/objectives";
import { useMoney } from "../../lib/privacy";
import { benchmarkName, orderedBenchmarks } from "../objectives/benchmarkStory";
import { CONQUESTS_HREF, objectiveHref, OBJECTIVES_HREF } from "../objectives/objectiveLinks";
import { indexScore, scoreboardHeading } from "../objectives/scoreboardStory";
import { orderedActive, stepLabel } from "../objectives/steps";
import { conquestCount, NO_OBJECTIVES, objectiveLine } from "./homeStory";
import { PartLink } from "./PartLink";

export const OBJECTIVES_ID = "objetivos";

const NAME = "Objetivos";

type GoalLineProps = { objective: Objective; all: readonly Objective[]; index: number };

/** Um objetivo de valor: quanto do caminho foi andado, na barra neutra que enche até a borda. */
function GoalLine({ objective, all, index }: Readonly<GoalLineProps>) {
  const money = useMoney();
  const line = objectiveLine(objective, money);
  const step = stepLabel(objective, all);
  const width = Math.min(Math.max(line.percent, 0), 100);
  return (
    <li className="home-objective">
      <span className="home-objective__name">
        <a className="home-objective__link" href={objectiveHref(objective.id)}>
          {objectiveName(objective)}
        </a>
        {step && <span className="objective-step">{step}</span>}
      </span>
      <strong className="home-objective__figure">{line.percentText}</strong>
      <span className="home-objective__track" aria-hidden="true">
        <span className="home-objective__fill chart-grow-x" style={{ width: `${width}%`, ...staggerIndex(index) }} />
      </span>
      <span className="home-objective__detail">{[line.amounts, ...line.notes].join(" · ")}</span>
    </li>
  );
}

/** Um objetivo de índice não tem caminho para encher: o veredito vem em palavra, sem barra. */
function IndexLine({ objective }: Readonly<{ objective: BenchmarkObjective }>) {
  const { missing, verdict } = indexScore(objective);
  return (
    <li className="home-objective">
      <span className="home-objective__name">
        <a className="home-objective__link" href={objectiveHref(objective.id)}>
          {benchmarkName(objective)}
        </a>
      </span>
      <strong className={cx("home-objective__figure", verdict && `benchmark-verdict benchmark-verdict--${verdict}`)}>{missing.figure}</strong>
      {missing.note && <span className="home-objective__detail">{missing.note}</span>}
    </li>
  );
}

const WAITING = [1, 2, 3, 4];

function ObjectivesWaiting() {
  return (
    <output className="home-objectives" aria-label="Carregando os objetivos">
      {WAITING.map((row) => (
        <span key={row} className="home-objective" aria-hidden="true">
          <Skeleton height="1em" width="60%" radius={6} />
          <Skeleton height="1em" width="5ch" radius={6} />
          <span className="home-objective__track" />
          <span className="home-objective__detail">
            <Skeleton height="1em" width="70%" radius={6} />
          </span>
        </span>
      ))}
    </output>
  );
}

/** O título-conclusão do placar de Planejar; sem nenhum em andamento, diz isso. */
function headingOf(objectives: readonly Objective[], indexes: readonly BenchmarkObjective[]): string {
  const active = objectives.some((o) => o.status === "active") || indexes.some((o) => o.status === "active");
  return active ? scoreboardHeading(objectives, indexes) : "Nenhum objetivo em andamento";
}

/**
 * "Quanto do caminho já andei?": os objetivos em andamento, com o percentual do
 * placar de Planejar (na renda, só pelo recebido) e os dois números em reais.
 */
export function ObjectivesSummary({ index }: Readonly<{ index: number }>) {
  const goals = useObjectives();
  const benchmarks = useBenchmarkObjectives();
  const all = goals.data?.objectives ?? [];
  const allIndexes = benchmarks.data?.objectives ?? [];
  const active = orderedActive(all);
  const activeIndexes = orderedBenchmarks(allIndexes.filter((o) => o.status === "active"));
  const conquests = [...all, ...allIndexes].filter((o) => o.status === "achieved").length;
  const isPending = goals.isPending || benchmarks.isPending;
  const isError = goals.data === undefined;
  const nothing = !isError && !benchmarks.isError && all.length + allIndexes.length === 0;
  // Sem conclusão para contar, o nome do painel é o título; com ela, vai acima.
  const plain = !isPending && (isError || nothing);

  let title = <>{NAME}</>;
  if (isPending) title = <Skeleton height="1em" width="16ch" radius={6} />;
  else if (!plain) title = <>{headingOf(all, allIndexes)}</>;

  return (
    <Panel
      id={OBJECTIVES_ID}
      tabIndex={-1}
      className="home-block jump-target m-enter"
      style={staggerIndex(index)}
      eyebrow={plain ? undefined : NAME}
      title={title}
      subtitle="Quanto do caminho até cada objetivo já foi andado."
    >
      {isPending && <ObjectivesWaiting />}
      {!isPending && isError && <PartError what="os objetivos" onRetry={() => void goals.refetch()} />}
      {nothing && !isPending && (
        <p className="home-block__text">
          {NO_OBJECTIVES} <PartLink href={OBJECTIVES_HREF}>Criar um objetivo</PartLink>
        </p>
      )}
      {!isPending && active.length + activeIndexes.length > 0 && (
        <ul className="home-objectives" aria-label="Objetivos em andamento">
          {active.map((objective, position) => (
            <GoalLine key={objective.id} objective={objective} all={all} index={position} />
          ))}
          {activeIndexes.map((objective) => (
            <IndexLine key={objective.id} objective={objective} />
          ))}
        </ul>
      )}
      {!isPending && !isError && benchmarks.data === undefined && (
        <PartError what="os objetivos de índice" onRetry={() => void benchmarks.refetch()} />
      )}
      {!isPending && conquests > 0 && (
        <p className="home-block__note">
          {conquestCount(conquests)}. <PartLink href={CONQUESTS_HREF}>Ver as conquistas</PartLink>
        </p>
      )}
      {!nothing && (
        <div className="home-block__foot">
          <PartLink href={OBJECTIVES_HREF}>Ver os objetivos</PartLink>
        </div>
      )}
    </Panel>
  );
}
