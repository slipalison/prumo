import { useState, type ReactNode } from "react";
import { errorMessage } from "../../api/client";
import { useChooseStrategy, useClearStrategy } from "../../api/strategyQueries";
import type { BasketClassMembers, EtaPair, GoalEffect, StrategiesResponse, StrategyClassShare, StrategyEntry } from "../../api/strategyTypes";
import type { AssetClass } from "../../api/types";
import { HowToRead } from "../../components/HowToRead";
import { IconCheck } from "../../components/icons";
import { Panel } from "../../components/Layout";
import { Term } from "../../components/Term";
import { useToast } from "../../components/toastContext";
import { CLASS_META } from "../../lib/assetClasses";
import { cx } from "../../lib/cx";
import { formatPercent, joinNames } from "../../lib/format";
import { formatMonth } from "../../lib/objectives";
import { useMoney } from "../../lib/privacy";
import { jumpTo } from "../../lib/jumpTo";
import { boardClassesLine, boardOutsideLine } from "./basketStory";
import { basketPageHref, contributeHref } from "./rulerStory";
import { ValueTimeStrip } from "./ValueTimeStrip";
import { ClassShareChips, type ShareClass } from "./ClassShareChips";
import { COPY } from "./strategyCopy";
import {
  boardSubtitle,
  boardTitle,
  boardYours,
  distanceText,
  etaParts,
  etaRangeText,
  gapText,
  notPayingClasses,
  pathName,
  requiredText,
  sameParams,
  sharesProblem,
  slightText,
  startsAbove,
} from "./strategyStory";

/** A seção do sob medida: a âncora é um botão (o hash é a rota da tela). */
const MIX_ANCHOR = "estrategias-mix";

/** `top` é a média de até 5 anos, `bottom` os 12 meses e `note` uma linha a mais (a faixa, "já basta"). */
type Cell = { top: ReactNode; bottom?: ReactNode; note?: ReactNode } | { span: ReactNode };

type Column = {
  key: string;
  header: ReactNode;
  /** O nome curto para o cartão do celular (o `::before` de cada linha). */
  label: string;
  /** "média · 12 meses" embaixo do nome. */
  pair?: boolean;
  cell: (entry: StrategyEntry) => Cell;
  /** O número da ordenação (o cabeçalho ordena ao clicar; a página abre na ordem fixa). */
  sort?: (entry: StrategyEntry) => number | null;
};

const dash = <span aria-label="sem valor">—</span>;

/** O prazo em reais de hoje e da época: cada parte inteira, a quebra só no "·" (E-I10). */
function EtaText({ pair }: Readonly<{ pair: EtaPair }>) {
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

function useColumns(data: StrategiesResponse): Column[] {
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
        top: e.eta ? <EtaText pair={e.eta} /> : dash,
        bottom: e.eta_12m ? <EtaText pair={e.eta_12m} /> : dash,
        note: e.eta_range ? etaRangeText(e.eta_range) : undefined,
      }),
      sort: (e) => (e.eta?.today.state === "eta" ? (e.eta.today.months ?? null) : null),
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

const pathNameOfClass = (part: StrategyClassShare) => (part.asset_class === "br_reits" ? "FIIs" : CLASS_META[part.asset_class].label);

type SortState = { key: string; direction: "ascending" | "descending" } | null;

/** O `aria-sort` do cabeçalho: só nas colunas que ordenam. */
function ariaSort(column: Column, sort: SortState): "ascending" | "descending" | "none" | undefined {
  if (!column.sort) return undefined;
  return sort?.key === column.key ? sort.direction : "none";
}

/**
 * O nome da coluna e a ordenação. Sem `Term`, o nome é o botão; com `Term`
 * (que é um botão), a seta ao lado é o botão de ordenar: botão não vai dentro
 * de botão.
 */
function SortHeader({ column, sort, onSort }: Readonly<{ column: Column; sort: SortState; onSort: () => void }>) {
  if (!column.sort) return <>{column.header}</>;
  // Texto puro é o próprio botão; nome com `Term` (um botão) leva a seta como botão ao lado.
  if (typeof column.header === "string") {
    return (
      <button type="button" className="paths-table__sort" onClick={onSort}>
        {column.header}
      </button>
    );
  }
  const active = sort?.key === column.key;
  return (
    <span className="paths-table__sort-term">
      {column.header}
      <button type="button" className="paths-table__sort-arrow" aria-label={`Ordenar por ${column.label}`} onClick={onSort}>
        <span aria-hidden="true">{arrowOf(active ? sort.direction : null)}</span>
      </button>
    </span>
  );
}

function arrowOf(direction: "ascending" | "descending" | null): string {
  if (direction === null) return "↕";
  return direction === "ascending" ? "↑" : "↓";
}

type PathsBoardProps = {
  data: StrategiesResponse;
  /** O sob medida no quadro (o `mix=` da consulta). */
  mix: StrategyClassShare[] | null;
  onMix: (mix: StrategyClassShare[] | null) => void;
  objectiveName: string;
};

/**
 * 2.1 Lado a lado: uma linha por caminho, na ordem fixa da Carteira; a mesma
 * medida se compara descendo a coluna. Cada célula tem a média de até 5 anos
 * em cima e os 12 meses embaixo. Abaixo de 1200 px de conteúdo, a tabela vira
 * um cartão por caminho (container query), com as mesmas linhas.
 */
export function PathsBoard({ data, mix, onMix, objectiveName: name }: Readonly<PathsBoardProps>) {
  const money = useMoney();
  const toast = useToast();
  const choose = useChooseStrategy();
  const clear = useClearStrategy();
  const columns = useColumns(data);
  const [sort, setSort] = useState<SortState>(null);
  const yours = boardYours(data, money);

  const rows = [...data.strategies];
  if (sort) {
    const column = columns.find((c) => c.key === sort.key);
    const value = (e: StrategyEntry) => column?.sort?.(e) ?? null;
    rows.sort((a, b) => {
      const va = value(a);
      const vb = value(b);
      // Sem número vai para o fim, nos dois sentidos.
      if (va === null) return vb === null ? 0 : 1;
      if (vb === null) return -1;
      return sort.direction === "ascending" ? va - vb : vb - va;
    });
  }

  const toggleSort = (key: string) =>
    setSort((current) => {
      if (current?.key !== key) return { key, direction: "ascending" };
      return current.direction === "ascending" ? { key, direction: "descending" } : null;
    });

  const onChoose = (entry: StrategyEntry) =>
    choose.mutate(
      { objectiveId: data.objective_id, strategy: entry.params },
      {
        onSuccess: () => toast({ tone: "success", message: `${pathName(entry.params)} vem escolhido no Aportar quando o objetivo for ${name}; você troca lá à vontade.` }),
        onError: (error) => toast({ tone: "error", message: errorMessage(error) }),
      },
    );
  const onClear = () =>
    clear.mutate(data.objective_id, {
      onSuccess: () => toast({ tone: "success", message: `Nenhum caminho vem escolhido no Aportar para ${name}.` }),
      onError: (error) => toast({ tone: "error", message: errorMessage(error) }),
    });

  const balanced = data.strategies.find((e) => e.params.kind === "balanced");
  const shareClasses: ShareClass[] = (balanced?.classes_once ?? []).map((c) => ({
    asset_class: c.asset_class,
    percent: c.percent_before,
    target_percent: c.target_percent,
  }));

  return (
    <Panel
      className="paths-board"
      title={boardTitle(data, money)}
      subtitle={boardSubtitle(data, money)}
      infoLabel="De onde vêm os números do quadro"
      info={COPY.board.info}
    >
      <ValueTimeStrip data={data} />
      <div className="paths-board__wrap">
        <table className="paths-table">
          <caption className="sr-only">Caminhos de aporte para {name}, lado a lado</caption>
          <thead>
            <tr>
              <th scope="col">Caminho</th>
              {columns.map((column) => (
                <th
                  key={column.key}
                  scope="col"
                  className="is-end"
                  aria-sort={ariaSort(column, sort)}
                >
                  <SortHeader column={column} sort={sort} onSort={() => toggleSort(column.key)} />
                  {column.pair && <span className="paths-table__pair">média · 12 meses</span>}
                </th>
              ))}
              <th scope="col" className="is-end">
                No Aportar
              </th>
            </tr>
          </thead>
          <tbody>
            {rows.map((entry, index) => {
              const chosen = data.chosen !== null && sameParams(entry.params, data.chosen);
              return (
                <tr key={entry.id} className={cx(chosen && "is-chosen")} style={{ ["--row" as string]: index }}>
                  <th scope="row" className="paths-table__name">
                    <span className="paths-table__title">{pathName(entry.params)}</span>
                    {entry.params.kind === "balanced" && entry.receiving_classes.length > 0 && (
                      <span className="paths-table__note">
                        onde o Aportar poria: {joinNames(entry.receiving_classes.map((c) => CLASS_META[c].label))}
                      </span>
                    )}
                    {entry.basket && entry.basket.length > 0 && entry.params.kind === "basket" && (
                      <BasketNote basket={entry.basket} href={basketPageHref(data.objective_id, entry.params.classes)} />
                    )}
                    {chosen && (
                      <span className="paths-table__chosen">
                        <IconCheck width={14} height={14} aria-hidden="true" /> {COPY.board.chosenNote}
                      </span>
                    )}
                    {entry.custom && (
                      <span className="paths-table__custom">
                        <button type="button" className="link-btn" onClick={() => jumpTo(MIX_ANCHOR)}>
                          Editar divisão
                        </button>
                        <button type="button" className="link-btn" onClick={() => onMix(null)} aria-label={`Tirar do quadro: ${pathName(entry.params)}`}>
                          Tirar
                        </button>
                      </span>
                    )}
                  </th>
                  {columns.map((column) => {
                    const cell = column.cell(entry);
                    if ("span" in cell) {
                      return (
                        <td key={column.key} data-label="Conta" className="paths-table__gap">
                          {cell.span}
                        </td>
                      );
                    }
                    return (
                      <td key={column.key} data-label={column.label} className="is-end">
                        <span className="paths-table__top">{cell.top}</span>
                        {cell.bottom !== undefined && <span className="paths-table__bottom">{cell.bottom}</span>}
                        {cell.note !== undefined && <span className="paths-table__note-line">{cell.note}</span>}
                      </td>
                    );
                  })}
                  <td className="is-end paths-table__action" data-label="No Aportar">
                    {chosen ? (
                      <span className="paths-table__chosen-action">
                        <span>
                          <IconCheck width={14} height={14} aria-hidden="true" /> Escolhida
                        </span>
                        <button type="button" className="link-btn" onClick={onClear} disabled={clear.isPending} aria-label={`Tirar a escolha: ${pathName(entry.params)}`}>
                          Tirar
                        </button>
                      </span>
                    ) : (
                      <button
                        type="button"
                        className="btn btn--ghost paths-table__choose"
                        onClick={() => onChoose(entry)}
                        disabled={choose.isPending}
                        aria-label={`Escolher para o Aportar: ${pathName(entry.params)}`}
                      >
                        Escolher
                      </button>
                    )}
                    {entry.gap === null && (
                      <a className="paths-table__go" href={contributeHref(data.objective_id, entry.params)} aria-label={`Aportar por este caminho: ${pathName(entry.params)}`}>
                        Aportar por este caminho
                      </a>
                    )}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>

      <MixBuilder classes={shareClasses} mix={mix} onMix={onMix} notPaying={notPayingClasses(data.strategies)} />

      <HowToRead measures={COPY.board.measures} scale={COPY.board.scale} yours={yours ?? undefined} />
    </Panel>
  );
}

/** A célula do nome da cesta: os membros por classe e quantos estão fora, com o link para a página Cesta (mesmo objetivo e classes). */
function BasketNote({ basket, href }: Readonly<{ basket: BasketClassMembers[]; href: string }>) {
  const outside = boardOutsideLine(basket);
  return (
    <>
      <span className="paths-table__note">{boardClassesLine(basket)}</span>
      <span className="paths-table__note">
        {outside}{" "}
        <a className="link-btn" href={href}>
          Ver a cesta
        </a>
      </span>
    </>
  );
}

/** Montar um direcionado com mais de uma classe: à vista, embaixo do quadro. */

type MixBuilderProps = {
  classes: ShareClass[];
  mix: StrategyClassShare[] | null;
  onMix: (mix: StrategyClassShare[] | null) => void;
  /** Objetivo de renda: as classes que não pagam proventos (o chip avisa). */
  notPaying: readonly AssetClass[];
};

function MixBuilder({ classes, mix, onMix, notPaying }: Readonly<MixBuilderProps>) {
  const [draft, setDraft] = useState<StrategyClassShare[]>(mix ?? []);
  const problem = sharesProblem(draft, "board");
  if (classes.length < 2) return null;
  return (
    <section id={MIX_ANCHOR} className="mix-builder" aria-labelledby="estrategias-mix-title" tabIndex={-1}>
      <h3 id="estrategias-mix-title" className="mix-builder__title">
        {COPY.mix.title}
      </h3>
      <p className="mix-builder__hint">{COPY.mix.hint}</p>
      <ClassShareChips legend="Classes do direcionado" classes={classes} shares={draft} onChange={setDraft} context="board" notPaying={notPaying} />
      <button type="button" className="btn btn--soft mix-builder__put" disabled={problem !== null} onClick={() => onMix(draft)}>
        {mix ? "Trocar no quadro" : "Pôr no quadro"}
      </button>
    </section>
  );
}

