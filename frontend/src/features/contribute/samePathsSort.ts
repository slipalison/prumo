import type { Objective } from "../../api/objectivesTypes";
import type { PathPlan } from "../../api/strategy";
import { paramsOf, type StrategiesResponse, type StrategyParams } from "../../api/strategyTypes";
import type { SortField, SortSpec } from "../../lib/sort";
import { headlineMonths, timeLabel, valueLabel } from "../strategy/headlineStory";
import { pathName, sameParams } from "../strategy/strategyStory";
import { headlineOf } from "./headline";

/*
 * A ordem de "O mesmo valor em cada caminho" (docs/design.md, "Ordenar tabelas
 * e listas"): por padrão, a do quadro de Estratégias (a que o servidor manda).
 * A linha do caminho do seletor anda com a ordem; o nome do caminho continua
 * sendo o botão que o escolhe, e a ordem fica no cabeçalho e no "Ordenar por".
 */

/** Um caminho que dá para escolher: o plano do servidor e o caminho no formato do seletor. */
export type SamePathRow = { plan: PathPlan; params: StrategyParams; selected: boolean };

/** As linhas na ordem do quadro (a ordem padrão, que desempata). */
export function samePathsRows(paths: readonly PathPlan[], current: StrategyParams): SamePathRow[] {
  return paths.flatMap((plan) => {
    const params = paramsOf(plan.strategy);
    return params ? [{ plan, params, selected: sameParams(params, current) }] : [];
  });
}

/** O tempo até chegar: do mais cedo, como diz o prazo (`N↑`). */
const TIME_PHRASES = ["Mais cedo primeiro", "Mais tarde primeiro"] as const;

/** Valor e Tempo de uma linha, como as células os escrevem: o caminho que não fecha a conta ("Sem conta") não tem número. */
function headlineFigures(row: SamePathRow, board: StrategiesResponse, objective: Objective): { capital: number | null; months: number | null } {
  const source = headlineOf(board.strategies, row.params);
  // Sem fonte, `source?.gap` é `undefined`, e também cai aqui.
  if (source?.gap !== null || source.headline.capital === null) return { capital: null, months: null };
  return { capital: source.headline.capital, months: headlineMonths(source.headline, objective) };
}

/**
 * Os campos da tabela, na ordem das colunas. A renda de 12 meses (o número de
 * baixo da célula) entra só no "Ordenar por", como campo próprio. Valor e
 * Tempo existem só quando as colunas deles estão na tela (`goal`).
 */
export function samePathsSortSpec(goal: { objective: Objective; board: StrategiesResponse } | null): SortSpec<SamePathRow> {
  const headline: SortField<SamePathRow>[] = goal
    ? [
        { key: "value", label: valueLabel(goal.objective), kind: "number", value: (row) => headlineFigures(row, goal.board, goal.objective).capital },
        {
          key: "time",
          label: timeLabel(goal.objective),
          kind: "number",
          first: "asc",
          phrases: TIME_PHRASES,
          value: (row) => headlineFigures(row, goal.board, goal.objective).months,
        },
      ]
    : [];
  return {
    id: "aportar.mesmo-valor",
    defaultLabel: "na ordem do quadro de Estratégias",
    fields: [
      { key: "path", label: "Caminho", kind: "text", value: (row) => pathName(row.params) },
      { key: "invested", label: "Investido", kind: "number", value: (row) => row.plan.goal_effect.invested },
      { key: "income", label: "Renda a mais por mês, média", kind: "number", value: (row) => row.plan.goal_effect.income_added },
      { key: "income_12m", label: "Renda a mais por mês, 12 meses", kind: "number", value: (row) => row.plan.goal_effect.income_added_12m },
      // A célula diz "sem metas por classe" quando não há veredito: sem número.
      {
        key: "distance",
        label: "Meta da carteira depois",
        kind: "number",
        value: (row) => (row.plan.goal_effect.verdict === null ? null : row.plan.goal_effect.distance_after),
      },
      ...headline,
    ],
  };
}
