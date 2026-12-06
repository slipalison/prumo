import { useId, useState, type ReactNode } from "react";
import type { UseQueryResult } from "@tanstack/react-query";
import type { Candidate, CandidatesPage } from "../../api/basketTypes";
import { errorMessage } from "../../api/client";
import { DataTable, type DataColumn } from "../../components/DataTable";
import { HowToRead } from "../../components/HowToRead";
import { IconAlert, IconInfo } from "../../components/icons";
import { Panel } from "../../components/Layout";
import { MagneticButton } from "../../components/MagneticButton";
import { Segmented } from "../../components/Segmented";
import { Skeleton } from "../../components/Skeleton";
import { Term } from "../../components/Term";
import { formatPercent } from "../../lib/format";
import type { Money } from "../../lib/money";
import { useMoney } from "../../lib/privacy";
import { useViewChoice } from "../../lib/viewChoice";
import { CriteriaCell, OutsideNotice } from "../market/CriteriaParts";
import {
  answeredOf,
  CRITERIA_HOW,
  EMPTY_STUDY_LIST,
  isSufficient,
  liquidityText,
  rangeText,
  ORIGIN_LABEL,
  SEC_OFF_PANEL,
  shortOutside,
  signed,
  studyHref,
  TABLE_OUTSIDE_NOTICE,
} from "../market/criteriaStory";
import { assetPath } from "../market/marketText";
import { basketClassTitle, basketYours, exclusionCounts, exclusionKey, fullScoreCell, membersLine, ruleOrder, scaleCell, stateCell } from "./basketStory";
import { markText, markTone } from "./strategyStory";

/*
 * Um painel por classe da visão 7 (telas-f2-h § 1.2): o título-contagem, os
 * membros, por que os outros ficaram fora (cada motivo filtra) e a tabela
 * inteira, todas as linhas. Abre "Pela regra da cesta"; "Pelo ticker" ao lado.
 * Sob cada membro de fora, o aviso fixo inteiro e os dois botões.
 */

type Order = "rule" | "ticker";
const ORDERS: readonly Order[] = ["rule", "ticker"];
const ORDER_OPTIONS = [
  { id: "rule" as const, label: "Pela regra da cesta" },
  { id: "ticker" as const, label: "Pelo ticker" },
];

const SUBTITLE =
  "A ordem é a regra da cesta, não um juízo: aderência, cobertura, quem já está na carteira, liquidez e ticker. Rendimento e preço não entram na ordem. Dentro da classe, o cenário divide em partes iguais, porque a nota completa de quem está fora não existe.";

/** Os membros de fora da carteira: a linha extra com o aviso inteiro. */
const outsideMember = (row: Candidate) => row.selected && !row.in_portfolio;

type Actions = {
  onOpen: (row: Candidate) => void;
  onAdd: (row: Candidate) => void;
};

/**
 * O ativo: ticker, nome, de onde vem e a régua que mediu. Quem está fora e não
 * é membro leva a forma curta do aviso (o membro de fora tem o inteiro logo
 * abaixo da linha).
 */
function AssetCell({ row }: Readonly<{ row: Candidate }>) {
  const { answered } = answeredOf(row);
  return (
    <span className="basket-asset">
      <a className="basket-asset__symbol" href={`#/${assetPath(row.symbol)}`}>
        {row.symbol}
      </a>
      <span className="basket-asset__name">{row.name}</span>
      <span className="basket-asset__meta">
        {ORIGIN_LABEL[row.origin]} · {scaleCell(row)}
      </span>
      {row.in_portfolio && <span className="basket-asset__meta">na carteira</span>}
      {!row.in_portfolio && !outsideMember(row) && <span className="basket-asset__meta">{shortOutside(answered, row.questions)}</span>}
    </span>
  );
}

/** A nota completa em duas linhas: o número (ou o intervalo) e, embaixo, de quem é. */
function FullScore({ row }: Readonly<{ row: Candidate }>) {
  if (row.in_portfolio || !row.full_score_range) return <>{fullScoreCell(row, signed)}</>;
  return (
    <span className="basket-two">
      <span className="basket-nowrap">{rangeText(row.full_score_range)}</span>
      <span className="basket-muted">possível</span>
    </span>
  );
}

function Marks({ row, money }: Readonly<{ row: Candidate; money: Money }>) {
  if (row.marks.length === 0) return <span className="basket-muted">—</span>;
  return (
    <ul className="yield-marks">
      {row.marks.map((mark) => {
        const tone = markTone(mark);
        return (
          <li key={mark.code} className={`yield-mark yield-mark--${tone}`}>
            {tone === "info" || tone === "up" ? <IconInfo width={13} height={13} aria-hidden="true" /> : <IconAlert width={13} height={13} aria-hidden="true" />}
            {markText(mark, money)}
          </li>
        );
      })}
    </ul>
  );
}

function StateCell({ row, page, money }: Readonly<{ row: Candidate; page: CandidatesPage; money: Money }>) {
  const state = stateCell(row, page.settings, money);
  return (
    <span className="basket-state">
      <span className={row.selected ? "basket-state__in" : "basket-state__text"}>{state}</span>
      {row.in_portfolio && (
        <a className="link-btn" href={`#/carteira?ativo=${encodeURIComponent(row.symbol)}&aba=nota`}>
          Abrir na aba Nota
        </a>
      )}
      {!row.in_portfolio && !row.selected && (
        <a className="link-btn" href={studyHref(row.symbol)}>
          Estudar
        </a>
      )}
      {outsideMember(row) && <span className="sr-only">O aviso de quem está fora vem logo abaixo, com Estudar e Adicionar à carteira.</span>}
    </span>
  );
}

function columnsOf(page: CandidatesPage, actions: Actions, money: Money): DataColumn<Candidate>[] {
  return [
    { key: "asset", label: "Ativo", rowHeader: true, cell: (row) => <AssetCell row={row} /> },
    {
      // A aderência e as respondidas já estão na célula da régua (o formato de toda tela): uma coluna só.
      key: "answers",
      label: "Respostas e aderência",
      header: (
        <>
          <Term id="parte-calculavel">Respostas</Term> e <Term id="aderencia">aderência</Term>
        </>
      ),
      align: "end",
      cell: (row) => <CriteriaCell criteria={{ ...row, sufficient: isSufficient(row) }} symbol={row.symbol} onOpen={() => actions.onOpen(row)} />,
    },
    {
      key: "full",
      label: "Nota completa",
      header: <Term id="nota-completa-possivel">Nota completa</Term>,
      align: "end",
      cell: (row) => <FullScore row={row} />,
    },
    {
      key: "yield",
      label: "Rendimento: média · 12 meses",
      align: "end",
      cell: (row) =>
        row.yield_percent === null ? (
          <span className="basket-muted">—</span>
        ) : (
          `${formatPercent(row.yield_percent, 2)} · ${formatPercent(row.yield_12m_percent ?? 0, 2)}`
        ),
    },
    { key: "marks", label: "Marcas", cell: (row) => <Marks row={row} money={money} /> },
    { key: "liquidity", label: "Liquidez", align: "end", cell: (row) => liquidityText(row.liquidity, money) },
    { key: "state", label: "Na cesta", cell: (row) => <StateCell row={row} page={page} money={money} /> },
  ];
}

type Filter = { reason: string | null; search: string };

function filtered(rows: readonly Candidate[], filter: Filter): Candidate[] {
  const needle = filter.search.trim().toLocaleLowerCase("pt-BR");
  return rows.filter((r) => {
    if (filter.reason && exclusionKey(r) !== filter.reason) return false;
    if (!needle) return true;
    return r.symbol.toLocaleLowerCase("pt-BR").includes(needle) || r.name.toLocaleLowerCase("pt-BR").includes(needle);
  });
}

type ReasonsProps = { page: CandidatesPage; reason: string | null; onReason: (reason: string | null) => void };

/** "Por que os outros ficaram fora": um motivo por linha, com a contagem; tocar filtra a tabela. */
function Reasons({ page, reason, onReason }: Readonly<ReasonsProps>) {
  const counts = exclusionCounts(page.rows);
  if (counts.length === 0) return null;
  return (
    <section className="basket-reasons" aria-label="Por que os outros ficaram fora">
      <h4 className="basket-reasons__title">Por que os outros ficaram fora</h4>
      <ul className="basket-reasons__list">
        {counts.map((c) => (
          <li key={c.key}>
            <button type="button" className="basket-reason" aria-pressed={reason === c.key} onClick={() => onReason(reason === c.key ? null : c.key)}>
              <span className="basket-reason__count">{c.count}</span> {c.label}
            </button>
          </li>
        ))}
      </ul>
    </section>
  );
}

type PanelProps = {
  query: UseQueryResult<CandidatesPage>;
  onOpen: (row: Candidate) => void;
  onAdd: (row: Candidate) => void;
};

/** O aviso de estudar sob a linha de um membro de fora, com Estudar e Adicionar à carteira. */
function outsideDetail(row: Candidate, onAdd: (row: Candidate) => void): ReactNode {
  if (!outsideMember(row)) return null;
  return (
    <OutsideNotice answered={answeredOf(row).answered} questions={row.questions}>
      <a className="btn btn--soft" href={studyHref(row.symbol)}>
        Estudar
      </a>
      <MagneticButton variant="ghost" magnetic={false} onClick={() => onAdd(row)}>
        Adicionar à carteira
      </MagneticButton>
    </OutsideNotice>
  );
}

function Loaded({ page, onOpen, onAdd }: Readonly<{ page: CandidatesPage } & Actions>) {
  const money = useMoney();
  const searchId = useId();
  const [order, setOrder] = useViewChoice<Order>("estrategias.cesta", ORDERS, "rule");
  const [filter, setFilter] = useState<Filter>({ reason: null, search: "" });
  const sorted = order === "rule" ? ruleOrder(page.rows) : [...page.rows].sort((a, b) => a.symbol.localeCompare(b.symbol));
  const rows = filtered(sorted, filter);
  const members = membersLine(page.rows);
  const anyOutside = page.rows.some((r) => !r.in_portfolio && !outsideMember(r));
  const yours = basketYours(page, money);
  const secOff = page.rows.some((r) => r.reading === "sec_disabled");
  const usClass = page.asset_class === "intl_stocks" || page.asset_class === "us_reits";
  const noStudyList = usClass && !page.rows.some((r) => r.origin.startsWith("us_"));
  const actions: Actions = { onOpen, onAdd };
  return (
    <>
      {secOff && <p className="criteria-evidence__reading">{SEC_OFF_PANEL}</p>}
      {noStudyList && (
        <p className="criteria-evidence__reading">
          {EMPTY_STUDY_LIST} <a href="#/mercado/seguidos">Mercado › Seguidos</a>.
        </p>
      )}
      {members && (
        <p className="basket-members">
          <span className="basket-members__label">Membros:</span> {members}
        </p>
      )}
      <Reasons page={page} reason={filter.reason} onReason={(reason) => setFilter((f) => ({ ...f, reason }))} />
      <div className="basket-tools">
        <div className="field basket-tools__search">
          <label htmlFor={searchId} className="field__label">
            Achar um ativo nesta tabela
          </label>
          <input
            id={searchId}
            className="text-input"
            type="search"
            placeholder="ticker ou nome"
            value={filter.search}
            onChange={(event) => setFilter((f) => ({ ...f, search: event.target.value }))}
          />
        </div>
        <Segmented label="Ordem da tabela" options={ORDER_OPTIONS} value={order} onChange={setOrder} />
      </div>
      {rows.length !== page.rows.length && (
        <p className="basket-showing">
          Mostrando {rows.length} de {page.rows.length} ·{" "}
          <button type="button" className="link-btn" onClick={() => setFilter({ reason: null, search: "" })}>
            Mostrar todos
          </button>
        </p>
      )}
      {anyOutside && (
        <p className="criteria-note" role="note">
          {TABLE_OUTSIDE_NOTICE}
        </p>
      )}
      <DataTable
        caption={basketClassTitle(page)}
        columns={columnsOf(page, actions, money)}
        rows={rows}
        rowKey={(row) => row.symbol}
        rowClassName={(row) => (row.selected ? "basket-row is-member" : "basket-row")}
        empty="Nenhum ativo desta classe com esse filtro."
        detail={(row) => outsideDetail(row, onAdd)}
        detailId={(row) => `cesta-${row.symbol}`}
        className="basket-table"
      />
      <HowToRead
        measures="Das suas perguntas ligadas a uma regra automática, quanto o dado público responde a favor, em cada ativo da classe, e quem passa nas regras da cesta."
        scale={CRITERIA_HOW.scale}
        yours={yours ?? undefined}
      />
    </>
  );
}

/** O painel de uma classe: esqueleto, erro com "Tentar de novo" ou a cesta. */
export function BasketClassPanel({ query, onOpen, onAdd }: Readonly<PanelProps>) {
  const page = query.data;
  return (
    <Panel title={page ? basketClassTitle(page) : "Montando a cesta"} titleAs="h3" subtitle={SUBTITLE} className="basket-panel" aria-busy={query.isFetching || undefined}>
      {query.isPending && <Skeleton height={260} />}
      {query.isError && !page && (
        <div className="criteria-section__error" role="alert">
          <p className="form-error">Não consegui montar a cesta desta classe agora. {errorMessage(query.error)}</p>
          <button type="button" className="link-btn" onClick={() => void query.refetch()}>
            Tentar de novo
          </button>
        </div>
      )}
      {page && <Loaded page={page} onOpen={onOpen} onAdd={onAdd} />}
    </Panel>
  );
}
