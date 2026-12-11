import { useRef, useState } from "react";
import { errorMessage } from "../../api/client";
import { useChooseStrategy, useClearStrategy } from "../../api/strategyQueries";
import type { BasketClassMembers, StrategiesResponse, StrategyClassShare, StrategyEntry } from "../../api/strategyTypes";
import type { AssetClass } from "../../api/types";
import { HowToRead } from "../../components/HowToRead";
import { IconCheck } from "../../components/icons";
import { Panel } from "../../components/Layout";
import { SortBar } from "../../components/SortBar";
import { SortHeader } from "../../components/SortHeader";
import { useToast } from "../../components/toastContext";
import { CLASS_META } from "../../lib/assetClasses";
import { cx } from "../../lib/cx";
import { joinNames } from "../../lib/format";
import { useMoney } from "../../lib/privacy";
import { jumpTo } from "../../lib/jumpTo";
import { orderKey, orderSentence, SORT_HEADERS_HINT } from "../../lib/sort";
import { useReorderGlide } from "../../lib/useReorderGlide";
import { ariaSortFor, type SortControl } from "../../lib/useSort";
import { boardClassesLine, boardOutsideLine } from "./basketStory";
import { basketPageHref, contributeHref } from "./rulerStory";
import { useColumns } from "./pathColumns";
import { ValueTimeStrip } from "./ValueTimeStrip";
import { ClassShareChips, type ShareClass } from "./ClassShareChips";
import { COPY } from "./strategyCopy";
import { boardSubtitle, boardTitle, boardYours, notPayingClasses, pathName, sameParams, sharesProblem } from "./strategyStory";

/** A seção do sob medida: a âncora é um botão (o hash é a rota da tela). */
const MIX_ANCHOR = "estrategias-mix";

type PathsBoardProps = {
  /** Os caminhos já na ordem escolhida (`StrategiesScreen` ordena uma vez para o quadro e as visões que o seguem). */
  data: StrategiesResponse;
  /** A ordem dos caminhos (`useSort` com `pathsSortSpec`). */
  sort: SortControl<StrategyEntry>;
  /** O sob medida no quadro (o `mix=` da consulta). */
  mix: StrategyClassShare[] | null;
  onMix: (mix: StrategyClassShare[] | null) => void;
  objectiveName: string;
};

/**
 * 2.1 Lado a lado: uma linha por caminho, na ordem escolhida (a fixa da
 * Carteira, por padrão); a mesma medida se compara descendo a coluna. O
 * "Ordenar por" fica no alto do painel e vale para a faixa de Valor e Tempo. Cada célula tem a média de até 5 anos
 * em cima e os 12 meses embaixo. Abaixo de 1200 px de conteúdo, a tabela vira
 * um cartão por caminho (container query), com as mesmas linhas.
 */
export function PathsBoard({ data, sort, mix, onMix, objectiveName: name }: Readonly<PathsBoardProps>) {
  const money = useMoney();
  const toast = useToast();
  const choose = useChooseStrategy();
  const clear = useClearStrategy();
  const columns = useColumns(data);
  const yours = boardYours(data, money);
  const rows = data.strategies;
  const body = useRef<HTMLTableSectionElement>(null);
  useReorderGlide(body, sort.enabled ? sort.spec.id : "", `${orderKey(sort.state)}#${rows.map((e) => e.id).join(",")}`);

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
      <SortBar sort={sort} className="paths-board__sort" />
      <ValueTimeStrip data={data} sort={sort} />
      <div className="paths-board__wrap">
        <table className="paths-table">
          <caption className="sr-only">
            Caminhos de aporte para {name}, lado a lado
            {sort.enabled && ` ${orderSentence(sort.spec, sort.state)} ${SORT_HEADERS_HINT}`}
          </caption>
          <thead>
            <tr>
              <th scope="col" aria-sort={ariaSortFor(sort, "path")}>
                <SortHeader sort={sort} by="path" label="Caminho" markTerms={false} />
              </th>
              {columns.map((column) => (
                <th key={column.key} scope="col" className="is-end" aria-sort={column.sort ? ariaSortFor(sort, column.key) : undefined}>
                  {column.sort ? (
                    <SortHeader
                      sort={sort}
                      by={column.key}
                      label={column.label}
                      name={typeof column.header === "string" ? undefined : column.header}
                      markTerms={false}
                      sub={column.pair ? "média · 12 meses" : undefined}
                      align="end"
                    />
                  ) : (
                    <>
                      {column.header}
                      {/* O espaço não se vê (a linha de baixo é bloco) e separa as palavras no nome da coluna. */}
                      {column.pair && <>{" "}<span className="paths-table__pair">média · 12 meses</span></>}
                    </>
                  )}
                </th>
              ))}
              <th scope="col" className="is-end">
                No Aportar
              </th>
            </tr>
          </thead>
          <tbody ref={body}>
            {rows.map((entry, index) => {
              const chosen = data.chosen !== null && sameParams(entry.params, data.chosen);
              return (
                <tr key={entry.id} data-key={entry.id} className={cx(chosen && "is-chosen")} style={{ ["--row" as string]: index }}>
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

