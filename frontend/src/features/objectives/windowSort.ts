import type { BenchmarkObjective, BenchmarkWindow } from "../../api/benchmarkTypes";
import type { SortField } from "../../lib/sort";

/**
 * A coluna Janela das tabelas por janela de um objetivo de índice (as seis
 * janelas, a carteira-sombra, o retorno para empatar): a ordem do servidor,
 * da janela mais curta à mais longa. É a ordem padrão das três.
 */
export function windowField(objective: BenchmarkObjective): SortField<BenchmarkWindow> {
  return {
    key: "window",
    label: "Janela",
    kind: "ordinal",
    rank: objective.windows.map((w) => w.window),
    phrases: ["Da mais curta à mais longa", "Da mais longa à mais curta"],
    value: (w) => w.window,
  };
}
