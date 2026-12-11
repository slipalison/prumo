import { keepPreviousData, useQueries } from "@tanstack/react-query";
import { objectivesApi, objectivesKeys } from "../../api/objectives";
import type { BenchmarkObjective } from "../../api/benchmarkTypes";
import type { Objective } from "../../api/objectivesTypes";
import { objectiveName } from "../../lib/objectives";
import type { SortSpec } from "../../lib/sort";
import { useSort, useStableOrder, type SortControl } from "../../lib/useSort";
import { benchmarkName, orderedBenchmarks } from "./benchmarkStory";
import { currentMonth } from "./needStory";
import { TIME_PHRASES } from "./needSort";
import { deadlineAmount, scoreProgress, whenMonths, type NeedState } from "./scoreboardStory";
import { orderedActive } from "./steps";

/*
 * A ordem do placar de Objetivos (`objetivos.placar`, docs/design.md,
 * "Ordenar tabelas e listas"). O padrão é a ordem das faixas (os degraus
 * juntos, os índices depois). As faixas "Em andamento" e "Seus objetivos" no
 * Aportar seguem esta ordem, sem controle próprio.
 */

/** Uma linha do placar: um objetivo de valor (com a conta do prazo) ou um "ganhar de um índice", com o degrau quando há. */
export type ScoreRow =
  | { kind: "goal"; objective: Objective; step: string | null; need: NeedState }
  | { kind: "index"; objective: BenchmarkObjective; step: string | null };

/**
 * Os campos são os números que a linha escreve. O índice não tem quanto
 * falta em reais, data, aporte nem barra: nessas colunas ele vai para o fim.
 * `today` (`AAAA-MM`) mede os meses até a data de "Quando chega".
 */
export function scoreboardSortSpec(today: string): SortSpec<ScoreRow> {
  return {
    id: "objetivos.placar",
    defaultLabel: "na ordem das faixas",
    fields: [
      { key: "name", label: "Objetivo", kind: "text", value: (row) => (row.kind === "goal" ? objectiveName(row.objective) : benchmarkName(row.objective)) },
      { key: "missing", label: "Quanto falta", kind: "number", value: (row) => (row.kind === "goal" ? Math.max(row.objective.missing, 0) : null) },
      {
        key: "when",
        label: "Quando chega",
        kind: "number",
        first: "asc",
        phrases: TIME_PHRASES,
        value: (row) => (row.kind === "goal" ? whenMonths(row.objective, today) : null),
      },
      { key: "deadline", label: "Para o prazo", kind: "number", value: (row) => (row.kind === "goal" ? deadlineAmount(row.objective, row.need) : null) },
      { key: "progress", label: "Andamento", kind: "number", value: (row) => (row.kind === "goal" ? scoreProgress(row.objective).percent : null) },
    ],
  };
}

type Listed<T> = ReadonlyArray<{ objective: T; step: string | null }>;

export type Scoreboard = { sort: SortControl<ScoreRow>; rows: ScoreRow[] };

/**
 * O placar na ordem escolhida: os objetivos de valor e os de índice, cada
 * grupo já na ordem das faixas (a ordem padrão é a de entrada). A conta do
 * prazo de cada objetivo é a mesma consulta da faixa (a mesma chave, uma ida
 * ao servidor só); com `needs: "when-sorted"` (o Aportar, que não mostra o
 * prazo) ela só é pedida quando a ordem é pelo prazo.
 *
 * A ordem fica parada quando um número muda na tela e se refaz uma vez quando
 * o aporte para o prazo chega a uma linha que estava calculando.
 */
export function useScoreboard(goals: Listed<Objective>, indexes: Listed<BenchmarkObjective>, needs: "always" | "when-sorted" = "always"): Scoreboard {
  const spec = scoreboardSortSpec(currentMonth());
  const sort = useSort(spec, { count: goals.length + indexes.length });
  const wanted = needs === "always" || sort.order?.by === "deadline";
  const queries = useQueries({
    queries: goals.map(({ objective }) => ({
      queryKey: objectivesKeys.need(objective.id, null),
      queryFn: () => objectivesApi.need(objective.id, null),
      enabled: wanted && objective.target_date !== null,
      retry: false,
      placeholderData: keepPreviousData,
    })),
  });
  const rows: ScoreRow[] = [
    ...goals.map((goal, index): ScoreRow => ({ kind: "goal", ...goal, need: { data: queries[index]?.data, failed: queries[index]?.isError ?? false } })),
    ...indexes.map((index): ScoreRow => ({ kind: "index", ...index })),
  ];
  // Só "Para o prazo" espera: a conta do aporte de cada objetivo com prazo, enquanto não chega nem falha.
  const loading = (row: ScoreRow, by: string) =>
    by === "deadline" && row.kind === "goal" && row.objective.target_date !== null && row.need.data === undefined && !row.need.failed;
  return { sort, rows: useStableOrder(rows, (row) => row.objective.id, spec, sort.state, { isLoading: loading }) };
}

/**
 * A posição de cada objetivo no placar de Objetivos, para uma lista que segue
 * a ordem dele sem controle próprio ("Seus objetivos", no Aportar). Recebe as
 * listas inteiras (de valor e de índice) e monta o placar como a tela de
 * Objetivos monta: em andamento, na ordem das faixas. A conta do prazo só é
 * pedida se a ordem for pelo prazo. O que o placar não conhece vai para o fim.
 */
export function useScoreboardRank(objectives: readonly Objective[], indexes: readonly BenchmarkObjective[]): (id: string) => number {
  const { rows } = useScoreboard(
    orderedActive(objectives).map((objective) => ({ objective, step: null })),
    orderedBenchmarks(indexes)
      .filter((objective) => objective.status === "active")
      .map((objective) => ({ objective, step: null })),
    "when-sorted",
  );
  const rank = new Map(rows.map((row, position) => [row.objective.id, position]));
  return (id) => rank.get(id) ?? rows.length;
}

/** Os itens na ordem do placar (estável: empate fica na ordem de entrada), com `pinned` fixo no topo. */
export function inScoreboardOrder<T extends { id: string }>(items: readonly T[], rank: (id: string) => number, pinned: string | null): T[] {
  const sorted = [...items].sort((a, b) => rank(a.id) - rank(b.id));
  if (pinned === null) return sorted;
  return [...sorted.filter((item) => item.id === pinned), ...sorted.filter((item) => item.id !== pinned)];
}
