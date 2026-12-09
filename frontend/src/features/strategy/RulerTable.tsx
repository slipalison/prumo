import type { Candidate, CandidatesPage, RulerFilter } from "../../api/basketTypes";
import { DataTable, type DataColumn } from "../../components/DataTable";
import { IconAlert, IconCheck, IconInfo } from "../../components/icons";
import { Term } from "../../components/Term";
import type { Money } from "../../lib/money";
import { useMoney } from "../../lib/privacy";
import { RulerTicks } from "../market/CriteriaParts";
import { countsText, studyHref } from "../market/criteriaStory";
import { assetPath } from "../market/marketText";
import { stateCell } from "./basketStory";
import { adherenceCell, fullScoreShort, hasNoMark, markShort, notPayingMark, pageCount, pageRange, rulerCaption, stateShort, yieldPair } from "./rulerStory";
import { markText, markTone } from "./strategyStory";

/*
 * A régua de uma classe na página Cesta, numa linha de 40 px (design-engineer
 * § 3): o detalhe de leitura única vai para o `title` do selo (e para o leitor
 * de tela, escrito), e os rótulos repetidos sobem para o cabeçalho ("média ·
 * 12 meses", "por dia", "possível"). O aviso inteiro de estudar fica uma vez,
 * acima da tabela; cada linha de fora da carteira tem o link "Estudar".
 */

type Actions = { onOpen: (row: Candidate) => void };

/** Ticker, nome cortado (inteiro no `title`) e as marcas que explicam por que a linha aparece. */
function AssetCell({ row, filter }: Readonly<{ row: Candidate; filter: RulerFilter }>) {
  const no = hasNoMark(row, filter);
  const notPaying = notPayingMark(row);
  return (
    <span className="ruler-asset">
      <a className="ruler-asset__symbol" href={`#/${assetPath(row.symbol)}`}>
        {row.symbol}
      </a>
      <span className="ruler-asset__name" title={row.name}>
        {row.name}
      </span>
      {row.in_portfolio && <span className="ruler-pill">na carteira</span>}
      {no && <span className="ruler-pill ruler-pill--no">{no}</span>}
      {notPaying && (
        <span className="ruler-pill ruler-pill--warn" title={notPaying.reason}>
          {notPaying.label}
          <span className="sr-only">: {notPaying.reason}</span>
        </span>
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

/** As marcas do rendimento em selo curto; a frase inteira no `title` e no leitor de tela. */
function MarksCell({ row, money }: Readonly<{ row: Candidate; money: Money }>) {
  if (row.marks.length === 0) return <span className="ruler-muted">—</span>;
  return (
    <span className="ruler-marks">
      {row.marks.slice(0, 2).map((mark) => {
        const tone = markTone(mark);
        const full = markText(mark, money);
        return (
          <span key={mark.code} className={`yield-mark yield-mark--${tone} ruler-mark`} title={full}>
            {tone === "info" || tone === "up" ? <IconInfo width={12} height={12} aria-hidden="true" /> : <IconAlert width={12} height={12} aria-hidden="true" />}
            <span aria-hidden="true">{markShort(mark)}</span>
            <span className="sr-only">{full}</span>
          </span>
        );
      })}
    </span>
  );
}

/** O estado na cesta em selo (palavra e borda dizem o estado, nunca só a cor) e o link da linha. */
function StateCell({ row, page, money }: Readonly<{ row: Candidate; page: CandidatesPage; money: Money }>) {
  const state = stateShort(row);
  const full = stateCell(row, page.settings, money);
  return (
    <span className="ruler-state">
      <span className={`ruler-status ruler-status--${state.tone}`} title={full}>
        {state.tone === "in" && <IconCheck width={12} height={12} aria-hidden="true" />}
        <span aria-hidden="true">{state.label}</span>
        <span className="sr-only">{full}</span>
      </span>
      {row.in_portfolio ? (
        <a className="link-btn" href={`#/carteira?ativo=${encodeURIComponent(row.symbol)}&aba=nota`}>
          Abrir na aba Nota
        </a>
      ) : (
        <a className="link-btn" href={studyHref(row.symbol)} aria-label={`Estudar ${row.symbol}`}>
          Estudar
        </a>
      )}
    </span>
  );
}

function columnsOf(page: CandidatesPage, filter: RulerFilter, actions: Actions, money: Money): DataColumn<Candidate>[] {
  return [
    { key: "asset", label: "Ativo", rowHeader: true, cell: (row) => <AssetCell row={row} filter={filter} /> },
    {
      key: "answers",
      label: "Respostas",
      header: (
        <>
          <Term id="parte-calculavel">Respostas</Term> · não
        </>
      ),
      cell: (row) => <AnswersCell row={row} onOpen={() => actions.onOpen(row)} />,
    },
    { key: "adherence", label: "Aderência", header: <Term id="aderencia">Aderência</Term>, align: "end", cell: (row) => <AdherenceCell row={row} /> },
    {
      key: "full",
      label: "Nota possível",
      header: <Term id="nota-completa-possivel">Nota completa possível</Term>,
      align: "end",
      cell: (row) => <span className="ruler-nowrap">{fullScoreShort(row)}</span>,
    },
    {
      key: "yield",
      label: "Rendimento",
      header: "Rendimento média · 12 meses",
      align: "end",
      cell: (row) => <span className="ruler-nowrap">{yieldPair(row)}</span>,
    },
    {
      key: "liquidity",
      label: "Liquidez",
      header: "Liquidez por dia",
      align: "end", cell: (row) => (row.liquidity === null ? <span className="ruler-muted">—</span> : money.compact(row.liquidity)) },
    { key: "marks", label: "Marcas", cell: (row) => <MarksCell row={row} money={money} /> },
    { key: "state", label: "Na cesta", cell: (row) => <StateCell row={row} page={page} money={money} /> },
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

type TableProps = { page: CandidatesPage; filter: RulerFilter; onOpen: (row: Candidate) => void };

/** A tabela da régua de uma classe, uma página por vez, com o cabeçalho preso. */
export function RulerTable({ page, filter, onOpen }: Readonly<TableProps>) {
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
    />
  );
}
