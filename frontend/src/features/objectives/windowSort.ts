import type { BenchmarkObjective, BenchmarkWindow } from "../../api/benchmarkTypes";
import type { SortField, SortSpec } from "../../lib/sort";
import { indexLabel, objectiveTarget } from "./benchmarkStory";

/** A ordem das seis janelas, dividida por todas as faixas de índice e pelo Placar de Estratégias. */
export const WINDOWS_SORT_ID = "objetivos.janelas";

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

/** A janela tem placar: a linha de números (a outra é a frase do motivo, sem números). */
export const scored = (w: BenchmarkWindow) => w.state === "scored" && w.verdict !== null;
/** O número de uma coluna, só na janela com placar. */
const ifScored = (pick: (w: BenchmarkWindow) => number | null) => (w: BenchmarkWindow) => (scored(w) ? pick(w) : null);

/** A tabela mostra a coluna do índice quando o alvo não é o próprio índice ("110% do CDI" mostra o CDI). */
export function showsIndex(objective: BenchmarkObjective): boolean {
  return objectiveTarget(objective) !== indexLabel(objective.index_code);
}

/**
 * A ordem das seis janelas de um objetivo (`objetivos.janelas`): o padrão é a
 * ordem do servidor, da janela mais curta à mais longa. A coluna do índice e a
 * do % do CDI só existem em parte dos objetivos: onde faltam, a tabela abre no
 * padrão e a ordem fica lembrada para as outras.
 */
export function windowsSpec(objective: BenchmarkObjective): SortSpec<BenchmarkWindow> {
  const fields: SortField<BenchmarkWindow>[] = [
    windowField(objective),
    { key: "from", label: "Período", kind: "date", value: (w) => (scored(w) ? w.from : null) },
    { key: "portfolio", label: "Carteira", kind: "number", value: ifScored((w) => w.portfolio_return_percent) },
    { key: "target", label: objectiveTarget(objective), kind: "number", value: ifScored((w) => w.target_return_percent) },
  ];
  if (showsIndex(objective)) fields.push({ key: "index", label: indexLabel(objective.index_code), kind: "number", value: ifScored((w) => w.index_return_percent) });
  fields.push(
    { key: "excess", label: "Excesso", kind: "number", value: ifScored((w) => w.excess_percent) },
    { key: "excess_annual", label: "Ao ano", kind: "number", value: ifScored((w) => w.excess_annual_percent) },
  );
  if (objective.index_code === "cdi") fields.push({ key: "percent_of_index", label: "% do CDI", kind: "number", value: ifScored((w) => w.percent_of_index) });
  fields.push(
    {
      key: "verdict",
      label: "Resultado",
      kind: "status",
      rank: ["below", "tie", "above"],
      phrases: ["Abaixo do alvo primeiro", "Acima do alvo primeiro"],
      value: (w) => (scored(w) ? w.verdict : null),
    },
    { key: "shadow", label: "Em reais", kind: "number", value: ifScored((w) => w.shadow?.difference ?? null) },
  );
  return { id: WINDOWS_SORT_ID, defaultIs: { by: "window", dir: "asc" }, fields };
}

/** O nome comum de uma coluna que muda de nome de um objetivo para outro. */
const COMMON_LABEL: Readonly<Record<string, string>> = { target: "Alvo", index: "Índice" };

/**
 * A ordem das seis janelas de várias faixas, para o "Ordenar por" único que
 * fica acima do conjunto (§ 2.10, "várias tabelas iguais"): os campos de todas,
 * na ordem das colunas, e o alvo e o índice com o nome comum ("Alvo",
 * "Índice") quando cada faixa tem o seu. Cada tabela lê a mesma ordem pelos
 * próprios campos (`withSpec`), com os nomes das colunas dela.
 */
export function sharedWindowsSpec(objectives: readonly BenchmarkObjective[]): SortSpec<BenchmarkWindow> {
  const specs = objectives.map(windowsSpec);
  const first = specs[0];
  if (!first || specs.length === 1) return first ?? { id: WINDOWS_SORT_ID, defaultIs: { by: "window", dir: "asc" }, fields: [] };
  const all = specs.flatMap((spec) => spec.fields);
  const keys = [...new Set(all.map((field) => field.key))];
  // A ordem das colunas: a da tabela mais completa, com o que só as outras têm no fim.
  const widest = specs.reduce((a, b) => (b.fields.length > a.fields.length ? b : a), first);
  const ordered = [...widest.fields.map((field) => field.key), ...keys.filter((key) => !widest.fields.some((field) => field.key === key))];
  const fields = ordered.flatMap((key) => {
    const same = all.filter((field) => field.key === key);
    const field = same[0];
    if (!field) return [];
    const names = new Set(same.map((f) => f.label));
    return [names.size > 1 ? { ...field, label: COMMON_LABEL[key] ?? field.label } : field];
  });
  return { id: WINDOWS_SORT_ID, defaultIs: { by: "window", dir: "asc" }, fields };
}
