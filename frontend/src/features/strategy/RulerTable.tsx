import type { Candidate, CandidatesPage, RulerFilter } from "../../api/basketTypes";
import { AssetIcon } from "../../components/AssetIcon";
import { DataTable, StatusPill, type DataColumn, type Status } from "../../components/DataTable";
import { IconAlert, IconInfo } from "../../components/icons";
import { Term } from "../../components/Term";
import { Toggletip } from "../../components/Toggletip";
import type { Money } from "../../lib/money";
import { useMoney } from "../../lib/privacy";
import type { SortControl } from "../../lib/useSort";
import { RulerTicks } from "../market/CriteriaParts";
import { countsText, studyHref } from "../market/criteriaStory";
import { assetPath } from "../market/marketText";
import { stateCell } from "./basketStory";
import { adherenceCell, fullScoreShort, hasNoMark, markShort, notPayingMark, pageCount, pageRange, rulerCaption, stateShort, yieldPair } from "./rulerStory";
import { markText, markTone } from "./strategyStory";

/*
 * A régua de uma classe na página Cesta, numa linha de 40 px (design-engineer
 * § 3): o detalhe de leitura única abre no Toggletip do selo (toque, teclado e
 * mouse; o nome do gatilho já diz a frase inteira ao leitor de tela), os selos
 * são StatusPill, e os rótulos repetidos sobem para o cabeçalho ("média · 12
 * meses", "por dia", "possível"). O aviso inteiro de estudar fica uma vez,
 * acima da tabela; cada linha de fora da carteira tem o link "Estudar", neutro
 * (o dourado é do dinheiro e da ação principal; E-I6 e E-I7 da revisão).
 */

type Actions = { onOpen: (row: Candidate) => void };

/** Ticker, nome cortado (inteiro no `title`) e as marcas que explicam por que a linha aparece. */
function AssetCell({ row, filter }: Readonly<{ row: Candidate; filter: RulerFilter }>) {
  const no = hasNoMark(row, filter);
  const notPaying = notPayingMark(row);
  return (
    <span className="ruler-asset">
      <AssetIcon symbol={row.symbol} name={row.name} assetClass={row.asset_class} size="sm" />
      <a className="ruler-asset__symbol" href={`#/${assetPath(row.symbol)}`}>
        {row.symbol}
      </a>
      <span className="ruler-asset__name" title={row.name}>
        {row.name}
      </span>
      {row.in_portfolio && <StatusPill status="info">na carteira</StatusPill>}
      {no && <StatusPill status="off">{no}</StatusPill>}
      {notPaying && (
        <Toggletip label={`${notPaying.label}: ${notPaying.reason}`} content={notPaying.reason} className="ruler-tip">
          <StatusPill status="attention">{notPaying.label}</StatusPill>
        </Toggletip>
      )}
    </span>
  );
}

/** A régua em traços e "1 não": tocar abre "De onde vem". */
function AnswersCell({ row, onOpen }: Readonly<{ row: Candidate; onOpen: () => void }>) {
  const rules = row.yes + row.no + row.no_data;
  if (rules === 0) return <span className="ruler-muted">sem régua</span>;
  return (
    <button type="button" className="ruler-answers" onClick={onOpen} aria-label={`${row.symbol}: ${countsText(row)}. De onde vem a régua dos seus critérios`}>
      <RulerTicks counts={row} />
      <span className={row.no > 0 ? "ruler-answers__no" : "ruler-answers__no is-zero"}>{row.no} não</span>
    </button>
  );
}

function AdherenceCell({ row }: Readonly<{ row: Candidate }>) {
  const cell = adherenceCell(row);
  return (
    <span className="ruler-adherence">
      <span className="ruler-adherence__value">{cell.value}</span> <span className="ruler-muted">{cell.detail}</span>
    </span>
  );
}

/**
 * As marcas do rendimento em selo curto, num Toggletip só por linha: o balão
 * traz as frases inteiras, e o nome do gatilho também (leitor de tela).
 */
function MarksCell({ row, money }: Readonly<{ row: Candidate; money: Money }>) {
  if (row.marks.length === 0) return <span className="ruler-muted">—</span>;
  const shown = row.marks.slice(0, 2);
  const full = shown.map((mark) => markText(mark, money));
  return (
    <Toggletip label={full.join("; ")} content={full.map((text) => <span key={text} className="ruler-tip__line">{text}</span>)} className="ruler-tip">
      <span className="ruler-marks">
        {shown.map((mark) => {
          const tone = markTone(mark);
          return (
            <span key={mark.code} className={`yield-mark yield-mark--${tone} ruler-mark`}>
              {tone === "info" || tone === "up" ? <IconInfo width={12} height={12} aria-hidden="true" /> : <IconAlert width={12} height={12} aria-hidden="true" />}
              {markShort(mark)}
            </span>
          );
        })}
      </span>
    </Toggletip>
  );
}

/** O estado na cesta em StatusPill: a palavra e o ícone dizem; a cor só reforça. */
const STATE_STATUS: Record<ReturnType<typeof stateShort>["tone"], Status> = { in: "ok", eligible: "info", out: "off" };

/** O estado na cesta (a frase inteira no Toggletip) e o link da linha, neutro. */
function StateCell({ row, page, money }: Readonly<{ row: Candidate; page: CandidatesPage; money: Money }>) {
  const state = stateShort(row);
  const full = stateCell(row, page.settings, money);
  return (
    <span className="ruler-state">
      <Toggletip label={`${state.label}: ${full}`} content={full} className="ruler-tip" align="end">
        <StatusPill status={STATE_STATUS[state.tone]}>{state.label}</StatusPill>
      </Toggletip>
      {row.in_portfolio ? (
        <a className="ruler-link" href={`#/carteira?ativo=${encodeURIComponent(row.symbol)}&aba=nota`}>
          Abrir na aba Nota
        </a>
      ) : (
        <a className="ruler-link" href={studyHref(row.symbol)} aria-label={`Estudar ${row.symbol}`}>
          Estudar
        </a>
      )}
    </span>
  );
}

function columnsOf(page: CandidatesPage, filter: RulerFilter, actions: Actions, money: Money): DataColumn<Candidate>[] {
  return [
    { key: "asset", label: "Ativo", rowHeader: true, sortBy: "symbol", cell: (row) => <AssetCell row={row} filter={filter} /> },
    {
      key: "answers",
      label: "Respostas",
      sortBy: "no",
      header: (
        <>
          <Term id="parte-calculavel">Respostas</Term> · não
        </>
      ),
      cell: (row) => <AnswersCell row={row} onOpen={() => actions.onOpen(row)} />,
    },
    { key: "adherence", label: "Aderência", header: <Term id="aderencia">Aderência</Term>, align: "end", sortBy: "adherence", cell: (row) => <AdherenceCell row={row} /> },
    {
      key: "full",
      label: "Nota possível",
      sortBy: "full_score",
      header: <Term id="nota-completa-possivel">Nota completa possível</Term>,
      align: "end",
      cell: (row) => <span className="ruler-nowrap">{fullScoreShort(row)}</span>,
    },
    {
      key: "yield",
      label: "Rendimento",
      sortBy: "yield",
      header: "Rendimento média · 12 meses",
      align: "end",
      cell: (row) => <span className="ruler-nowrap">{yieldPair(row)}</span>,
    },
    {
      key: "liquidity",
      label: "Liquidez",
      sortBy: "liquidity",
      header: "Liquidez por dia",
      align: "end", cell: (row) => (row.liquidity === null ? <span className="ruler-muted">—</span> : money.compact(row.liquidity)) },
    { key: "marks", label: "Marcas", cell: (row) => <MarksCell row={row} money={money} /> },
    { key: "state", label: "Na cesta", sortBy: "rule", cell: (row) => <StateCell row={row} page={page} money={money} /> },
  ];
}

type PagerProps = { page: number; pageSize: number; matched: number; onPage: (page: number) => void };

/** "51–100 de 103 · Anterior · Próxima": a paginação nomeada de 50. */
export function RulerPager({ page, pageSize, matched, onPage }: Readonly<PagerProps>) {
  const pages = pageCount(matched, pageSize);
  if (matched <= pageSize) return null;
  return (
    <nav className="ruler-pager" aria-label="Páginas da régua">
      <span className="ruler-pager__range">{pageRange(page, pageSize, matched)}</span>
      <button type="button" className="btn btn--ghost btn--sm" disabled={page <= 1} onClick={() => onPage(page - 1)}>
        Anterior
      </button>
      <button type="button" className="btn btn--ghost btn--sm" disabled={page >= pages} onClick={() => onPage(page + 1)}>
        Próxima
      </button>
    </nav>
  );
}

type TableProps = { page: CandidatesPage; filter: RulerFilter; sort: SortControl<Candidate>; onOpen: (row: Candidate) => void };

/**
 * A tabela da régua de uma classe, uma página por vez, com o cabeçalho preso.
 * As linhas vêm na ordem do servidor (a tela não reordena); os cabeçalhos
 * pedem outra ordem, e o "Ordenar por" mora na linha dos filtros.
 */
export function RulerTable({ page, filter, sort, onOpen }: Readonly<TableProps>) {
  const money = useMoney();
  const range = pageRange(page.page, page.page_size, page.matched);
  return (
    <DataTable
      caption={rulerCaption(page.asset_class, page.matched, range)}
      columns={columnsOf(page, filter, { onOpen }, money)}
      rows={page.rows}
      rowKey={(row) => row.symbol}
      rowClassName={(row) => (row.selected ? "ruler-row is-member" : "ruler-row")}
      empty="Nenhum ativo desta classe com esse filtro."
      className="ruler-table"
      sorting={sort}
      sortBar={false}
    />
  );
}
