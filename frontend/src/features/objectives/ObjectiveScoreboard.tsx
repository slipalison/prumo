import type { BenchmarkObjective } from "../../api/benchmarkTypes";
import type { Objective } from "../../api/objectivesTypes";
import { DataTable, type DataColumn } from "../../components/DataTable";
import { IconArrowRight } from "../../components/icons";
import { Panel } from "../../components/Layout";
import { jumpTo } from "../../lib/jumpTo";
import { objectiveName } from "../../lib/objectives";
import { useMoney } from "../../lib/privacy";
import { benchmarkName } from "./benchmarkStory";
import { CONQUESTS_ID } from "./objectiveLinks";
import {
  bandAnchor,
  conquestsLine,
  indexScore,
  SCOREBOARD_SUBTITLE,
  scoreboardHeading,
  scoreDeadline,
  scoreMissing,
  scoreProgress,
  scoreTarget,
  scoreWhen,
  type ScoreCell,
} from "./scoreboardStory";
import type { ScoreRow as Row, Scoreboard } from "./scoreboardSort";

/** O número e a base dele, embaixo. */
function Figure({ cell, tone }: Readonly<{ cell: ScoreCell; tone?: string | null }>) {
  return (
    <span className="objective-score__cell">
      <span className={tone ? `objective-score__figure benchmark-verdict benchmark-verdict--${tone}` : "objective-score__figure"}>{cell.figure}</span>
      {cell.note && <span className="objective-score__note">{cell.note}</span>}
    </span>
  );
}

/** O nome leva até a faixa (o app usa o hash para as rotas, então é botão, não âncora); embaixo, a meta e o prazo. */
function NameCell({ row }: Readonly<{ row: Row }>) {
  const money = useMoney();
  const name = row.kind === "goal" ? objectiveName(row.objective) : benchmarkName(row.objective);
  const target = row.kind === "goal" ? scoreTarget(row.objective, money) : indexScore(row.objective).target;
  return (
    <span className="objective-score__name">
      <span className="objective-score__title">
        <button type="button" className="objective-score__jump" onClick={() => jumpTo(bandAnchor(row.objective.id))}>
          {name}
        </button>
        {row.step && <span className="objective-step">{row.step}</span>}
      </span>
      <span className="objective-score__note">{target}</span>
    </span>
  );
}

function MissingCell({ row }: Readonly<{ row: Row }>) {
  const money = useMoney();
  if (row.kind === "goal") return <Figure cell={scoreMissing(row.objective, money)} />;
  const score = indexScore(row.objective);
  return <Figure cell={score.missing} tone={score.verdict} />;
}

function WhenCell({ row }: Readonly<{ row: Row }>) {
  return <Figure cell={row.kind === "goal" ? scoreWhen(row.objective) : indexScore(row.objective).when} />;
}

/** O aporte para o prazo: a mesma consulta da faixa (a mesma chave, então uma ida ao servidor só), pedida pelo placar. */
function DeadlineCell({ row }: Readonly<{ row: Row }>) {
  const money = useMoney();
  if (row.kind === "goal") return <Figure cell={scoreDeadline(row.objective, row.need, money)} />;
  return <Figure cell={indexScore(row.objective).deadline} />;
}

/** A barra fina de andamento, neutra: o dourado fica com o "Faltam" de cada faixa. */
function ProgressCell({ row }: Readonly<{ row: Row }>) {
  if (row.kind === "index") return <Figure cell={indexScore(row.objective).progress} />;
  const progress = scoreProgress(row.objective);
  const width = Math.min(Math.max(progress.percent, 0), 100);
  return (
    <span className="objective-score__cell objective-score__progress">
      <span className="objective-score__bar" aria-hidden="true">
        <span className="objective-score__fill" style={{ width: `${width}%` }} />
      </span>
      <span className="objective-score__figure">{progress.text}</span>
      {progress.note && <span className="objective-score__note">{progress.note}</span>}
    </span>
  );
}

const COLUMNS: DataColumn<Row>[] = [
  { key: "name", label: "Objetivo", rowHeader: true, sortBy: "name", cell: (row) => <NameCell row={row} /> },
  { key: "missing", label: "Quanto falta", sortBy: "missing", cell: (row) => <MissingCell row={row} /> },
  { key: "when", label: "Quando chega", sortBy: "when", cell: (row) => <WhenCell row={row} /> },
  { key: "deadline", label: "Para o prazo", sortBy: "deadline", cell: (row) => <DeadlineCell row={row} /> },
  { key: "progress", label: "Andamento", sortBy: "progress", cell: (row) => <ProgressCell row={row} /> },
];

type Props = {
  /** As linhas em andamento na ordem escolhida e o controle da ordem (`useScoreboard`): as faixas usam a mesma ordem. */
  board: Scoreboard;
  /** Todos os objetivos de valor e de índice (o título conta os prazos e os índices). */
  all: readonly Objective[];
  allIndexes: readonly BenchmarkObjective[];
  /** Quantas conquistas há no fim da página. */
  conquests: number;
};

/**
 * "Como estou em cada objetivo?", no alto de Objetivos (frente C,
 * 2026-12-09): uma linha por objetivo em andamento, com o nome levando até a
 * faixa inteira. Nada sai das faixas; o placar junta o número principal de
 * cada uma para comparar sem rolar. Ordena pela coluna (padrão: a ordem das
 * faixas), e as faixas logo abaixo seguem a ordem dele.
 */
export function ObjectiveScoreboard({ board, all, allIndexes, conquests }: Readonly<Props>) {
  const { rows, sort } = board;
  if (rows.length === 0) return null;
  return (
    <Panel
      className="objective-scoreboard"
      title={scoreboardHeading(all, allIndexes)}
      subtitle={SCOREBOARD_SUBTITLE}
    >
      <DataTable
        caption="Como está cada objetivo"
        columns={COLUMNS}
        rows={rows}
        rowKey={(row) => row.objective.id}
        className="objective-score"
        sorting={sort}
      />
      {conquests > 0 && (
        <p className="objective-score__conquests">
          {conquestsLine(conquests)} ·{" "}
          <button type="button" className="objective-score__jump" onClick={() => jumpTo(CONQUESTS_ID)}>
            Ver as conquistas <IconArrowRight width={14} height={14} aria-hidden="true" />
          </button>
        </p>
      )}
    </Panel>
  );
}
