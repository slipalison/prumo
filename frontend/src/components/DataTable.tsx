import { Fragment, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { cx } from "../lib/cx";
import { ariaSortOf, orderKey, orderSentence, SORT_HEADERS_HINT } from "../lib/sort";
import { useReorderGlide } from "../lib/useReorderGlide";
import type { SortControl } from "../lib/useSort";
import { IconAlert, IconCheck, IconClose, IconInfo } from "./icons";
import { SortBar } from "./SortBar";
import { ColumnHead, SortHeader } from "./SortHeader";
import { TermLabel } from "./Term";

export type DataColumn<T> = {
  key: string;
  /** O nome da coluna: vai no cabeçalho e, na tabela empilhada (celular), antes de cada valor. */
  label: string;
  /**
   * Um cabeçalho mais rico que o rótulo (com `Term` de `id`, por exemplo).
   * Texto puro aqui desliga a marca automática de termo do rótulo. Com
   * `sortBy`, um nó que não é texto vira o nome, e a seta ao lado é o botão.
   */
  header?: ReactNode;
  /** O ⓘ do cabeçalho: depois do nome (e do botão de ordenar, quando há). */
  headerInfo?: ReactNode;
  /** Uma linha pequena sob o nome no cabeçalho ("parte calculável"). */
  headerSub?: ReactNode;
  cell: (row: T) => ReactNode;
  /** Números e ações à direita. */
  align?: "start" | "end" | "center";
  /** A coluna que nomeia a linha (`<th scope="row">`): o ativo, a regra. Uma por tabela. */
  rowHeader?: boolean;
  /** Some na tabela empilhada (o detalhe que no celular fica na folha), menos quando é ela que ordena. */
  wideOnly?: boolean;
  /** Largura fixa da coluna (CSS), quando o conteúdo é previsível. */
  width?: string;
  /** O campo (`SortField.key` da `sorting`) que o cabeçalho desta coluna ordena. Sem ele, a coluna não ordena. */
  sortBy?: string;
};

type DataTableProps<T> = {
  /** O nome da tabela (`<caption>`); o leitor de tela o anuncia ao entrar. */
  caption: string;
  /** Mostra a legenda; sem isto ela fica só para o leitor de tela (o painel já tem título). */
  showCaption?: boolean;
  columns: DataColumn<T>[];
  /** As linhas já na ordem: a tabela não ordena (o Rastreador e a Cesta ordenam no servidor). */
  rows: readonly T[];
  rowKey: (row: T) => string;
  /** O que dizer quando não há linha (nunca uma tabela vazia muda). */
  empty?: ReactNode;
  /** Linhas de 44 px (alvo de toque) quando a linha tem botão. */
  cozy?: boolean;
  /** Empilha as linhas quando a largura do conteúdo é pequena (padrão: sim). */
  stack?: boolean;
  /** Classe por linha (para o estado da linha: atenção, desligada). */
  rowClassName?: (row: T) => string | undefined;
  /**
   * A linha aberta logo abaixo da linha (o detalhe que não cabe numa coluna):
   * `null` quando a linha está fechada. Quem abre é um botão do chamador, com
   * `aria-expanded` e `aria-controls` apontando para `detailId`. O estado
   * aberto é do chamador, pela chave da linha: ordenar não o fecha.
   */
  detail?: (row: T) => ReactNode | null;
  detailId?: (row: T) => string;
  /**
   * A ordenação (`useSort`): os cabeçalhos das colunas com `sortBy` viram
   * botões, só a coluna ativa leva `aria-sort`, a legenda diz a ordem, a coluna
   * ativa aparece no empilhado e as linhas deslizam ao reordenar.
   */
  sorting?: SortControl<T>;
  /**
   * Onde vai o "Ordenar por": acima da tabela (padrão) ou em outro lugar
   * (`false`), quando o chamador o põe na linha dos filtros ou acima de várias
   * tabelas que dividem a ordem.
   */
  sortBar?: boolean;
  /** As linhas de total, no `<tfoot>`: ficam sempre no fim, fora da ordem. */
  foot?: readonly T[];
  /** A lista nova ainda não chegou: a de agora fica, um tom abaixo, com `aria-busy`. */
  busy?: boolean;
  className?: string;
};

const ALIGN = { start: undefined, end: "is-end", center: "is-center" } as const;

/**
 * A tabela compacta das listas longas (regras da Análise, referências de
 * preço, ativos): uma linha de 40 px por item, cabeçalho pequeno, números
 * tabulares à direita. É uma `<table>` de verdade (o leitor de tela navega por
 * linha e coluna); larga demais, rola de lado; estreita, empilha.
 *
 * O bloco só vira rolagem lateral (`data-scrolls`) quando a tabela de fato não
 * cabe: tabela que cabe não tem `overflow`, e a área de toque do ⓘ no canto não
 * cria uma rolagem de 2 px. O balão do ⓘ vai para a camada de topo (`Toggletip`),
 * então nem a tabela que rola o corta.
 *
 * Com `sorting`, a tabela desenha o "Ordenar por" e os cabeçalhos que ordenam,
 * mas **não ordena**: recebe as linhas na ordem (`useStableOrder` no local, o
 * servidor no resto).
 */
export function DataTable<T>({
  caption,
  showCaption = false,
  columns,
  rows,
  rowKey,
  empty,
  cozy = false,
  stack = true,
  rowClassName,
  detail,
  detailId,
  sorting,
  sortBar = true,
  foot,
  busy = false,
  className,
}: Readonly<DataTableProps<T>>) {
  const isEmpty = rows.length === 0 && empty !== undefined;
  const wrap = useRef<HTMLDivElement>(null);
  const body = useRef<HTMLTableSectionElement>(null);
  const [scrolls, setScrolls] = useState(false);
  const sorted = sorting?.enabled ? sorting : undefined;
  const keys = rows.map(rowKey);
  useReorderGlide(body, sorted ? sorted.spec.id : "", `${orderKey(sorted?.displayed ?? null)}#${keys.join("\u0001")}`);
  useLayoutEffect(() => {
    const block = wrap.current;
    const table = block?.firstElementChild;
    if (!block || !(table instanceof HTMLElement) || typeof ResizeObserver === "undefined") return;
    const measure = () => setScrolls(table.offsetWidth > block.clientWidth + 1);
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(block);
    observer.observe(table);
    return () => observer.disconnect();
  }, [isEmpty]);
  if (isEmpty) {
    return <p className="data-table__empty">{empty}</p>;
  }
  const active = sorted?.order?.by;
  const waiting = busy || sorted?.pending === true;
  const cellClass = (column: DataColumn<T>) =>
    cx(
      ALIGN[column.align ?? "start"],
      column.wideOnly && !(column.sortBy !== undefined && column.sortBy === active) && "is-wide-only",
      column.sortBy !== undefined && column.sortBy === active && "is-sorted",
    );
  const cells = (row: T) =>
    columns.map((column) =>
      column.rowHeader ? (
        <th key={column.key} scope="row" className={cellClass(column)}>
          {column.cell(row)}
        </th>
      ) : (
        <td key={column.key} className={cellClass(column)} data-label={column.label}>
          {column.cell(row)}
        </td>
      ),
    );
  const table = (
    <div
      ref={wrap}
      data-scrolls={scrolls ? "" : undefined}
      className={cx("data-table", cozy && "data-table--cozy", stack && "data-table--stack", waiting && "is-refreshing", className)}
    >
      <table className="data-table__table" aria-busy={waiting || undefined}>
        <caption className={showCaption ? "data-table__caption" : "sr-only"}>
          {caption}
          {sorted && <span className="sr-only">{` ${orderSentence(sorted.spec, sorted.state)} ${SORT_HEADERS_HINT}`}</span>}
        </caption>
        <thead>
          <tr>
            {columns.map((column) => (
              <th
                key={column.key}
                scope="col"
                aria-sort={sorted?.order && column.sortBy !== undefined && column.sortBy === active ? ariaSortOf(sorted.order.dir) : undefined}
                className={cx(ALIGN[column.align ?? "start"], column.wideOnly && "is-wide-only")}
                style={column.width ? { width: column.width } : undefined}
              >
                {sorted && column.sortBy !== undefined ? (
                  <SortHeader
                    sort={sorted}
                    by={column.sortBy}
                    label={typeof column.header === "string" ? column.header : column.label}
                    name={column.header === undefined || typeof column.header === "string" ? undefined : column.header}
                    markTerms={typeof column.header !== "string"}
                    info={column.headerInfo}
                    sub={column.headerSub}
                    align={column.align}
                  />
                ) : column.headerInfo !== undefined || column.headerSub !== undefined ? (
                  // Sem ordem, o mesmo desenho: o ⓘ com o vão de sempre e a linha de baixo embaixo.
                  <ColumnHead name={column.header ?? <TermLabel>{column.label}</TermLabel>} info={column.headerInfo} sub={column.headerSub} align={column.align} />
                ) : (
                  (column.header ?? <TermLabel>{column.label}</TermLabel>)
                )}
              </th>
            ))}
          </tr>
        </thead>
        <tbody ref={body}>
          {rows.map((row, index) => {
            const opened = detail?.(row) ?? null;
            const key = keys[index] ?? rowKey(row);
            return (
              <Fragment key={key}>
                <tr data-key={key} className={cx(rowClassName?.(row), opened !== null && "is-open")}>
                  {cells(row)}
                </tr>
                {opened !== null && (
                  <tr data-key={`${key}:detail`} className="data-table__detail" id={detailId?.(row)}>
                    <td colSpan={columns.length}>{opened}</td>
                  </tr>
                )}
              </Fragment>
            );
          })}
        </tbody>
        {foot && foot.length > 0 && (
          <tfoot>
            {foot.map((row) => (
              <tr key={rowKey(row)} className={cx("data-table__foot", rowClassName?.(row))}>
                {cells(row)}
              </tr>
            ))}
          </tfoot>
        )}
      </table>
    </div>
  );
  if (!sorted || !sortBar) return table;
  return (
    <div className="data-table-block">
      <SortBar sort={sorted} />
      {table}
    </div>
  );
}

export type Status = "ok" | "attention" | "bad" | "off" | "nodata" | "info";

/** O texto de cada estado: o estado é dito, a cor e o ícone só reforçam. */
const STATUS_LABEL: Record<Status, string> = {
  ok: "Ok",
  attention: "Ponto a ver",
  bad: "Fora do limite",
  off: "Desligada",
  nodata: "Sem dado",
  info: "Informação",
};

const STATUS_ICON: Record<Status, ReactNode> = {
  ok: <IconCheck width={14} height={14} />,
  attention: <IconAlert width={14} height={14} />,
  bad: <IconClose width={14} height={14} />,
  off: null,
  nodata: <IconInfo width={14} height={14} />,
  info: <IconInfo width={14} height={14} />,
};

type StatusPillProps = {
  status: Status;
  /** Troca o texto padrão ("Pago", "A pagar"); o texto é obrigatório na tela, nunca só a cor. */
  children?: ReactNode;
};

/** O selo de estado de uma linha: ícone + texto, borda tracejada no que não conta. */
export function StatusPill({ status, children }: Readonly<StatusPillProps>) {
  return (
    <span className={cx("status-pill", `status-pill--${status}`)}>
      {STATUS_ICON[status]}
      {children ?? STATUS_LABEL[status]}
    </span>
  );
}
