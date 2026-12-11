import type { ReactNode } from "react";
import type { EtaPair, GoalEffect, StrategiesResponse, StrategyClassShare, StrategyEntry } from "../../api/strategyTypes";
import { Term } from "../../components/Term";
import { CLASS_META } from "../../lib/assetClasses";
import { formatPercent, joinNames } from "../../lib/format";
import { formatMonth } from "../../lib/objectives";
import { useMoney } from "../../lib/privacy";
import type { SortField, SortSpec } from "../../lib/sort";
import { headlineRows, samePair, timeLabel, valueLabel, type HeadlineRow } from "./headlineStory";
import { distanceText, etaParts, etaRangeText, gapText, pathName, requiredText, slightText, startsAbove } from "./strategyStory";

/*
 * As colunas do quadro dos caminhos (2.1) e a ordem que sai delas: o
 * cabeçalho ordena pelo número que a célula escreve em cima, com a mesma
 * conta. `StrategiesScreen` ordena uma vez, e o quadro, a faixa de Valor e
 * Tempo, os pequenos múltiplos e o Mês a mês recebem os caminhos na ordem.
 */

/** `top` é a média de até 5 anos, `bottom` os 12 meses e `note` uma linha a mais (a faixa, "já basta"). */
export type Cell = { top: ReactNode; bottom?: ReactNode; note?: ReactNode } | { span: ReactNode };

export type Column = {
  key: string;
  header: ReactNode;
  /** O nome curto para o cartão do celular (o `::before` de cada linha). */
  label: string;
  /** "média · 12 meses" embaixo do nome. */
  pair?: boolean;
  cell: (entry: StrategyEntry) => Cell;
  /** O número da ordenação: o de cima da célula, pela mesma conta que a monta. Sem ele, a coluna não ordena. */
  sort?: (entry: StrategyEntry) => number | null;
  /** Tempo até chegar: abre do mais cedo, com as frases do tempo. */
  time?: boolean;
};

const dash = <span aria-label="sem valor">—</span>;

/** O prazo em reais de hoje e da época: cada parte inteira, a quebra só no "·" (E-I10). */
function etaText(pair: EtaPair): ReactNode {
  const [today, nominal] = etaParts(pair);
  return (
    <>
      <span className="paths-table__nowrap">{today}</span> · <span className="paths-table__nowrap">{nominal}</span>
    </>
  );
}

function effectOf(entry: StrategyEntry): GoalEffect | null {
  return entry.goal_effect_path ?? entry.goal_effect_once;
}

export function useColumns(data: StrategiesResponse): Column[] {
  const money = useMoney();
  const income = data.kind === "monthly_income";
  const floor = data.income_mode === "floor";
  const brl = (v: number | null) => (v === null ? dash : money.brl(v));
  const pct = (v: number | null) => (v === null ? dash : formatPercent(v, 2));

  const distance: Column = {
    key: "distance",
    label: "Distância da meta hoje → fim",
    header: (
      <>
        <Term id="distancia-meta">Distância da meta</Term> hoje → fim
      </>
    ),
    cell: (e) => {
      const effect = effectOf(e);
      if (data.goal_distance === null) return { top: "sem metas por classe" };
      return { top: effect ? distanceText(effect) : dash, bottom: e.goal_effect_path ? undefined : "depois de um aporte" };
    },
    sort: (e) => effectOf(e)?.distance_after ?? null,
  };
  const turning: Column = {
    key: "turning",
    label: "Virada",
    header: <Term id="ponto-de-virada">Virada</Term>,
    cell: (e) => {
      const effect = effectOf(e);
      if (e.params.kind === "balanced" || !effect) return { top: dash };
      if (effect.turning_point && effect.turning_point > 0) return { top: `os primeiros ${money.brl(effect.turning_point)}` };
      if (!startsAbove(e)) return { top: dash };
      // Já acima da meta: cada real afasta, mesmo quando o valor move menos de 0,05 p.p.
      return { top: "afasta desde o primeiro real", bottom: slightText(effect) ?? undefined };
    },
  };
  const back: Column = {
    key: "back",
    label: "Aporte de volta no fim",
    header: (
      <>
        <Term id="aporte-de-volta">Aporte de volta</Term> no fim
      </>
    ),
    cell: (e) => {
      const effect = effectOf(e);
      if (!effect) return { top: dash };
      if (effect.needs_selling_after.length > 0) return { top: "não volta sem vender" };
      const outside = e.params.kind === "balanced" ? undefined : `fora de ${joinNames(e.params.classes.map((c) => pathNameOfClass(c)))}`;
      return { top: money.brl(effect.back_to_target_after), bottom: outside };
    },
    sort: (e) => effectOf(e)?.back_to_target_after ?? null,
  };

  if (!income) {
    return [
      {
        key: "income",
        label: "Renda por mês depois",
        pair: true,
        header: "Renda por mês depois",
        cell: (e) => (e.gap ? { span: gapText(e.gap) } : { top: brl(e.income_after), bottom: brl(e.income_after_12m) }),
        sort: (e) => e.income_after,
      },
      {
        key: "largest",
        label: "Maior fatia de um ativo depois",
        header: "Maior fatia de um ativo depois",
        cell: (e) => (e.largest_asset_after ? { top: `${e.largest_asset_after.symbol}, ${formatPercent(e.largest_asset_after.percent)}` } : { top: dash }),
        sort: (e) => e.largest_asset_after?.percent ?? null,
      },
      distance,
      turning,
      back,
    ];
  }

  // O capital do outro modo que não fecha diz por quê (o mês sem provento, nada rende), em vez do traço sozinho.
  const otherModeCell = (e: StrategyEntry): Cell =>
    e.capital_other_mode === null && e.gap_other_mode
      ? { top: gapText(e.gap_other_mode) }
      : { top: brl(e.capital_other_mode), bottom: brl(e.capital_other_mode_12m) };
  const capitalAverage: Column = {
    key: "capital-average",
    label: "Capital: renda média",
    pair: true,
    header: "Capital: renda média",
    cell: (e) => (floor ? otherModeCell(e) : { top: brl(e.capital), bottom: brl(e.capital_12m) }),
    sort: (e) => (floor ? e.capital_other_mode : e.capital),
  };
  const capitalFloor: Column = {
    key: "capital-floor",
    label: "Capital: todo mês",
    pair: true,
    header: "Capital: todo mês",
    cell: (e) => (floor ? { top: brl(e.capital), bottom: brl(e.capital_12m) } : otherModeCell(e)),
    sort: (e) => (floor ? e.capital : e.capital_other_mode),
  };
  const deadline = data.deadline && !data.deadline_passed ? formatMonth(data.deadline) : null;
  const required = (e: StrategyEntry): Cell => {
    if (!deadline) return { top: "sem prazo" };
    const note = e.required_note?.already_enough && (e.required_contribution ?? 0) > 0 ? "o aporte de hoje já basta" : undefined;
    return {
      top: requiredText(e.required_contribution, e.required_note, money),
      bottom: requiredText(e.required_contribution_12m, null, money),
      note,
    };
  };
  const numeric: Column[] = [
    {
      key: "yield",
      label: "Rendimento do dinheiro novo",
      pair: true,
        header: <Term id="dinheiro-novo">Rendimento do dinheiro novo</Term>,
      cell: (e) => ({ top: pct(e.net_yield_percent), bottom: pct(e.net_yield_12m_percent) }),
      sort: (e) => e.net_yield_percent,
    },
    ...(floor ? [capitalFloor, capitalAverage] : [capitalAverage, capitalFloor]),
    {
      key: "eta",
      // Na renda, o Tempo da faixa é o do recebido; esta coluna é a previsão, e diz (I8 da revisão do designer).
      label: "Previsão com o aporte de hoje (hoje · época)",
      pair: true,
      header: "Previsão com o aporte de hoje (hoje · época)",
      cell: (e) => ({
        top: e.eta ? etaText(e.eta) : dash,
        bottom: e.eta_12m ? etaText(e.eta_12m) : dash,
        note: e.eta_range ? etaRangeText(e.eta_range) : undefined,
      }),
      sort: (e) => (e.eta?.today.state === "eta" ? (e.eta.today.months ?? null) : null),
      time: true,
    },
    {
      key: "required",
      label: deadline ? `Aporte por mês até ${deadline}` : "Aporte por mês até o prazo",
      pair: true,
      header: deadline ? `Aporte por mês até ${deadline}` : "Aporte por mês até o prazo",
      cell: required,
      sort: (e) => e.required_contribution,
    },
  ];
  // Linha que não fecha: o motivo ocupa as colunas da conta; as da distância continuam.
  const [first, ...rest] = numeric;
  const spanned: Column[] = [
    { ...(first as Column), cell: (e) => (e.gap ? { span: gapText(e.gap) } : (first as Column).cell(e)) },
    ...rest.map((column) => ({ ...column, cell: (e: StrategyEntry) => (e.gap ? { top: dash } : column.cell(e)) })),
  ];
  return [...spanned, distance, turning, back];
}

export const pathNameOfClass = (part: StrategyClassShare) => (part.asset_class === "br_reits" ? "FIIs" : CLASS_META[part.asset_class].label);

/** A linha da faixa que fecha a conta (a que tem Valor e Tempo); a que não fecha ordena como sem dado. */
function closing(row: HeadlineRow | undefined): Extract<HeadlineRow, { capital: number }> | undefined {
  return row && "capital" in row ? row : undefined;
}

/** O tempo até chegar: do mais cedo, como diz o prazo (`N↑`). */
const TIME_PHRASES = ["Mais cedo primeiro", "Mais tarde primeiro"] as const;

/** A chave da ordem dos caminhos: uma ordem para o quadro, Valor e Tempo, pequenos múltiplos e Mês a mês. */
export const PATHS_SORT_ID = "estrategias.caminhos";

/**
 * A premissa de uma conta dos caminhos: o objetivo (meta, modo da renda,
 * aporte da premissa), o prazo e as classes de cada caminho (o sob medida e a
 * cesta). Outra premissa é outra conta: cada caminho dela é uma linha nova, e
 * a ordem é recalculada (§ 2.10 da spec, como quando entram linhas). A mesma
 * premissa calculada de novo em segundo plano não move as linhas.
 */
export function pathsPremise(data: StrategiesResponse): string {
  const classes = (params: StrategyEntry["params"]) => (params.kind === "balanced" ? [] : params.classes.map((part) => `${part.asset_class}=${part.share}`));
  const paths = data.strategies.map((entry) => `${entry.params.kind}:${classes(entry.params).join(",")}`);
  return [data.objective_id, data.target, data.income_mode ?? "", data.monthly_contribution, data.deadline ?? "", ...paths].join("|");
}

/** A chave de um caminho dentro da conta: muda com a premissa (`pathsPremise`), para a ordem acompanhar a conta nova. */
export function pathRowKey(premise: string, entry: Pick<StrategyEntry, "id">): string {
  return `${premise}#${entry.id}`;
}

/**
 * A ordem dos caminhos (caso B, "na ordem fixa dos caminhos"): o Caminho, o
 * Valor e o Tempo da faixa de cima (quando ela tem linhas) e as colunas do
 * quadro que ordenam, pelo número de cima. Os números de 12 meses entram só
 * no "Ordenar por", como campos próprios. "Virada" e "No Aportar" não ordenam.
 */
export function pathsSortSpec(data: StrategiesResponse, columns: readonly Column[]): SortSpec<StrategyEntry> {
  const headlines = new Map(headlineRows(data).map((row) => [row.entry.id, row]));
  const strip: SortField<StrategyEntry>[] = samePair(data)
    ? []
    : [
        { key: "capital", label: valueLabel(data), kind: "number", value: (e) => closing(headlines.get(e.id))?.capital },
        { key: "time", label: timeLabel(data), kind: "number", first: "asc", phrases: TIME_PHRASES, value: (e) => closing(headlines.get(e.id))?.months },
      ];
  const board = columns.flatMap((column): SortField<StrategyEntry>[] => {
    const value = column.sort;
    if (!value) return [];
    const field: SortField<StrategyEntry> = column.time
      ? { key: column.key, label: column.label, kind: "number", first: "asc", phrases: TIME_PHRASES, value }
      : { key: column.key, label: column.label, kind: "number", value };
    if (column.key === "income") return [field, { key: "income_12m", label: "Renda depois (12 meses)", kind: "number", value: (e) => (e.gap ? null : e.income_after_12m) }];
    if (column.key === "yield") return [field, { key: "yield_12m", label: "Rendimento do dinheiro novo (12 meses)", kind: "number", value: (e) => (e.gap ? null : e.net_yield_12m_percent) }];
    return [field];
  });
  return {
    id: PATHS_SORT_ID,
    defaultLabel: "na ordem fixa dos caminhos",
    fields: [{ key: "path", label: "Caminho", kind: "text", value: (e) => pathName(e.params) }, ...strip, ...board],
  };
}

