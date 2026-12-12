import { useId, useRef, type ReactNode } from "react";
import { useContributionDays, useContributionEntries } from "../../api/contributions";
import {
  CONTRIBUTIONS_PAGE_SIZE,
  type ContributionDay,
  type ContributionDaysPage,
  type ContributionEntry,
  type ContributionFilters,
  type ContributionKindCounts,
  type ContributionListInclude,
  type ContributionListKind,
  type ContributionListQuery,
} from "../../api/contributionsTypes";
import { errorMessage } from "../../api/client";
import { DataTable, type DataColumn } from "../../components/DataTable";
import { IconCheck } from "../../components/icons";
import { Panel } from "../../components/Layout";
import { Segmented } from "../../components/Segmented";
import { Skeleton } from "../../components/Skeleton";
import { SortBar } from "../../components/SortBar";
import { AssetIcon } from "../../components/AssetIcon";
import { CLASS_META } from "../../lib/assetClasses";
import { cx } from "../../lib/cx";
import { useMoney } from "../../lib/privacy";
import { orderKey, orderParams, orderSentence, type SortSpec } from "../../lib/sort";
import { useReorderGlide } from "../../lib/useReorderGlide";
import { useServerSort, useSort, withCount, type SortControl } from "../../lib/useSort";
import { useViewChoice } from "../../lib/viewChoice";
import { DayBlock } from "./ContributionItems";
import { itemDetail, itemKindLabel, itemValue, originText, type ItemContext } from "./contributionsText";
import { dayLabel } from "./contributionsDates";
import { daysCountText, entriesCountText } from "./contributionsStory";
import type { ListState } from "./listState";

type View = "days" | "entries";

const VIEWS = [
  { id: "days", label: "Por aporte" },
  { id: "entries", label: "Por lançamento" },
] as const;
const VIEW_IDS: readonly View[] = ["days", "entries"];

const KIND_LABEL: Record<ContributionListKind, string> = { buy: "Compras", withdrawal: "Vendas e resgates", amortization: "Amortizações" };
const INCLUDE_LABEL: Record<ContributionListInclude, string> = { opening: "Saldo inicial", transfers: "Transferências" };
const KIND_COUNT: Record<ContributionListKind | ContributionListInclude, keyof ContributionKindCounts> = {
  buy: "buy",
  withdrawal: "withdrawal",
  amortization: "amortization",
  opening: "opening",
  transfers: "transfers",
};

function daysSpec(all: boolean): SortSpec<ContributionDay> {
  return {
    id: "aportes.por-aporte",
    defaultIs: { by: "date", dir: "desc" },
    fields: [
      { key: "date", label: "Data", kind: "date", value: (d) => d.date },
      { key: "bought", label: "Valor", kind: "number", value: (d) => d.bought },
      { key: "net", label: "Líquido", kind: "number", value: (d) => d.net },
      { key: "items", label: "Itens", kind: "number", value: (d) => d.items.length },
      ...(all ? [{ key: "portfolio", label: "Carteira", kind: "text" as const, value: (d: ContributionDay) => d.portfolio_id }] : []),
    ],
  };
}

function entriesSpec(all: boolean): SortSpec<ContributionEntry> {
  return {
    id: "aportes.por-lancamento",
    defaultIs: { by: "date", dir: "desc" },
    fields: [
      { key: "date", label: "Data", kind: "date", value: (e) => e.date },
      { key: "symbol", label: "Ativo", kind: "text", value: (e) => e.symbol ?? e.display_name },
      { key: "asset_class", label: "Classe", kind: "text", value: (e) => e.asset_class },
      { key: "kind", label: "Tipo", kind: "text", value: (e) => e.kind },
      { key: "quantity", label: "Quantidade", kind: "number", value: (e) => e.quantity },
      { key: "unit_price", label: "Preço", kind: "number", value: (e) => e.unit_price },
      { key: "fees", label: "Taxas", kind: "number", value: (e) => e.fees },
      { key: "value", label: "Valor", kind: "number", value: (e) => e.value },
      { key: "origin", label: "Origem", kind: "text", value: (e) => e.origin },
      ...(all ? [{ key: "portfolio", label: "Carteira", kind: "text" as const, value: (e: ContributionEntry) => e.portfolio_id }] : []),
    ],
  };
}

type ListProps = {
  filters: ContributionFilters;
  enabled: boolean;
  state: ListState;
  onState: (next: ListState) => void;
  /** "14 aportes, de 01/01/2026 a 11/12/2026": a contagem e o período do subtítulo. */
  periodText: string;
  context: ItemContext;
};

/** "3 aportes e 1 retirada" (Por aporte, os blocos pelo que são) ou "41 lançamentos" (Por lançamento). */
function countText(view: View, days: ContributionDaysPage | undefined, total: number): string {
  if (view === "entries") return entriesCountText(total);
  return days ? daysCountText(days.counts) : "";
}

/**
 * Todos os aportes (proposta § 4.8): Por aporte (um bloco por dia × carteira,
 * com os itens escritos embaixo) ou Por lançamento (uma linha por lançamento).
 * Os chips de Tipo ligam e desligam compras, vendas e amortizações; os de
 * "Também mostrar" trazem o saldo inicial e as transferências, que nunca
 * entram nos números. O servidor ordena e corta em páginas de 50.
 */
export function ContributionsList({ filters, enabled, state, onState, periodText, context }: Readonly<ListProps>) {
  const all = context.portfolioName !== null;
  const [view, setView] = useViewChoice<View>("aportes.lista", VIEW_IDS, "days");
  const top = useRef<HTMLDivElement>(null);
  const firstPage = () => onState({ ...state, page: 1 });
  const dayOrder = useSort(daysSpec(all), { count: 0, server: true, onGesture: firstPage });
  const entryOrder = useSort(entriesSpec(all), { count: 0, server: true, onGesture: firstPage });
  const order = view === "days" ? orderParams(dayOrder.spec, dayOrder.state) : orderParams(entryOrder.spec, entryOrder.state);
  const query: ContributionListQuery = {
    kinds: state.kinds,
    include: state.include,
    sort: order?.sort ?? "date",
    direction: order?.direction ?? "desc",
    page: state.page,
  };
  const days = useContributionDays(filters, query, enabled && view === "days");
  const entries = useContributionEntries(filters, query, enabled && view === "entries");
  useServerSort(dayOrder, days);
  useServerSort(entryOrder, entries);
  const active = view === "days" ? days : entries;
  const total = active.data?.total ?? 0;
  const counts = active.data?.kinds;
  const sortBar = view === "days" ? <SortBar sort={withCount(dayOrder, total)} /> : <SortBar sort={withCount(entryOrder, total)} />;
  const goTo = (page: number) => {
    onState({ ...state, page });
    top.current?.scrollIntoView({ block: "start" });
  };
  const sentence = view === "days" ? orderSentence(dayOrder.spec, dayOrder.displayed) : orderSentence(entryOrder.spec, entryOrder.displayed);

  return (
    <Panel
      id="todos-os-aportes"
      tabIndex={-1}
      title="Todos os aportes"
      subtitle={active.data ? `${countText(view, days.data, total)}, ${periodText}. ${sentence}` : periodText}
      className="contrib-list"
      info="Cada aporte é um dia de compras numa carteira; as vendas, resgates e amortizações do mesmo dia aparecem junto, como retiradas. Editar e apagar um lançamento é na folha do ativo (toque no nome dele). O saldo inicial e as transferências entre carteiras não contam como aporte: ligue em Também mostrar para vê-los."
      infoLabel="Sobre Todos os aportes"
    >
      <div ref={top} className="contrib-list__top">
        <div className="contrib-controls">
          <div className="contrib-controls__group">
            <span className="contrib-controls__label">Ver como</span>
            <Segmented
              label="Visão de Todos os aportes"
              options={VIEWS}
              value={view}
              onChange={(next) => {
                setView(next);
                firstPage();
              }}
              className="contrib-segmented"
            />
          </div>
        </div>
        <KindChips state={state} counts={counts} onState={onState} sortBar={sortBar} />
      </div>
      <ListBody view={view} days={days} entries={entries} order={{ days: dayOrder, entries: entryOrder }} context={context} />
      <Pager page={state.page} total={total} onPage={goTo} />
    </Panel>
  );
}

type ChipsProps = { state: ListState; counts: ContributionKindCounts | undefined; onState: (next: ListState) => void; sortBar: ReactNode };

/** Tipo (ligados por padrão) e Também mostrar (desligados), com a contagem à vista; o "Ordenar por" fecha a linha. */
function KindChips({ state, counts, onState, sortBar }: Readonly<ChipsProps>) {
  const ids = { kinds: useId(), include: useId() };
  const toggleKind = (kind: ContributionListKind) => {
    const kinds = state.kinds.includes(kind) ? state.kinds.filter((k) => k !== kind) : [...state.kinds, kind];
    onState({ ...state, kinds: (["buy", "withdrawal", "amortization"] as const).filter((k) => kinds.includes(k)), page: 1 });
  };
  const toggleInclude = (include: ContributionListInclude) => {
    const next = state.include.includes(include) ? state.include.filter((k) => k !== include) : [...state.include, include];
    onState({ ...state, include: (["opening", "transfers"] as const).filter((k) => next.includes(k)), page: 1 });
  };
  const chip = (on: boolean, label: string, count: number | undefined, onClick: () => void) => (
    <button type="button" className={cx("chip", "contrib-chip", on && "is-active")} aria-pressed={on} onClick={onClick}>
      {on && <IconCheck aria-hidden="true" width={14} height={14} className="contrib-chip__check" />}
      {label}
      {count !== undefined && <span className="contrib-chip__count">{count}</span>}
    </button>
  );
  return (
    <div className="contrib-list__filters">
      <div className="contrib-list__chips">
        <span id={ids.kinds} className="field__label">
          Tipo
        </span>
        <fieldset className="chips" aria-labelledby={ids.kinds}>
          {(["buy", "withdrawal", "amortization"] as const).map((kind) => (
            <span key={kind}>{chip(state.kinds.includes(kind), KIND_LABEL[kind], counts?.[KIND_COUNT[kind]], () => toggleKind(kind))}</span>
          ))}
        </fieldset>
      </div>
      <div className="contrib-list__chips">
        <span id={ids.include} className="field__label">
          Também mostrar
        </span>
        <fieldset className="chips" aria-labelledby={ids.include}>
          {(["opening", "transfers"] as const).map((include) => (
            <span key={include}>{chip(state.include.includes(include), INCLUDE_LABEL[include], counts?.[KIND_COUNT[include]], () => toggleInclude(include))}</span>
          ))}
        </fieldset>
      </div>
      <div className="contrib-list__sort">{sortBar}</div>
    </div>
  );
}

type Query<T> = { data?: T; isPending: boolean; isError: boolean; isFetching: boolean; isPlaceholderData: boolean; error: unknown; refetch: () => unknown };

type BodyProps = {
  view: View;
  days: Query<{ days: ContributionDay[] }>;
  entries: Query<{ entries: ContributionEntry[] }>;
  order: { days: SortControl<ContributionDay>; entries: SortControl<ContributionEntry> };
  context: ItemContext;
};

function ListBody({ view, days, entries, order, context }: Readonly<BodyProps>) {
  const active = view === "days" ? days : entries;
  if (active.isPending && !active.data) {
    return (
      <div className="contrib-list__loading" aria-hidden="true">
        <Skeleton height={64} radius={12} />
        <Skeleton height={64} radius={12} />
        <Skeleton height={64} radius={12} />
      </div>
    );
  }
  if (active.isError && !active.data) {
    return (
      <div className="contrib-error" role="alert">
        <p className="form-error">Não consegui carregar a lista agora. {errorMessage(active.error)}</p>
        <button type="button" className="link-btn" onClick={() => void active.refetch()}>
          Tentar de novo
        </button>
      </div>
    );
  }
  const busy = active.isFetching && active.isPlaceholderData;
  if (view === "entries") return <EntriesTable rows={entries.data?.entries ?? []} sort={order.entries} busy={busy} context={context} />;
  return <DaysList days={days.data?.days ?? []} sort={order.days} busy={busy} context={context} />;
}

function DaysList({ days, sort, busy, context }: Readonly<{ days: ContributionDay[]; sort: SortControl<ContributionDay>; busy: boolean; context: ItemContext }>) {
  const list = useRef<HTMLOListElement>(null);
  useReorderGlide(list, sort.spec.id, `${orderKey(sort.displayed)}#${days.map((d) => d.key).join(",")}`);
  if (days.length === 0) return <p className="field__hint">Nenhum aporte com esses filtros nesse período.</p>;
  return (
    <ol ref={list} className="contrib-days sort-list" aria-busy={busy || undefined} aria-label="Aportes">
      {days.map((day) => (
        <DayBlock key={day.key} day={day} context={context} />
      ))}
    </ol>
  );
}

function entryColumns(context: ItemContext, money: ReturnType<typeof useMoney>): DataColumn<ContributionEntry>[] {
  const columns: DataColumn<ContributionEntry>[] = [
    { key: "date", label: "Data", sortBy: "date", cell: (e) => dayLabel(e.date) },
    {
      key: "asset",
      label: "Ativo",
      sortBy: "symbol",
      rowHeader: true,
      cell: (e) => (
        <span className="contrib-entry__asset">
          <AssetIcon size="sm" symbol={e.symbol} name={e.display_name} assetClass={e.asset_class} />
          <span>
            <strong>{e.symbol ?? e.display_name}</strong>
            <span className="contrib-entry__class">{CLASS_META[e.asset_class].shortLabel}</span>
          </span>
        </span>
      ),
    },
    { key: "kind", label: "Tipo", sortBy: "kind", cell: (e) => itemKindLabel(e, context) },
    { key: "detail", label: "Quantidade e preço", sortBy: "quantity", cell: (e) => itemDetail(e, money) },
    { key: "fees", label: "Taxas", sortBy: "fees", align: "end", cell: (e) => (e.fees > 0 ? money.brl(e.fees) : "—") },
    {
      key: "value",
      label: "Valor",
      sortBy: "value",
      align: "end",
      cell: (e) => <strong>{itemValue(e, money)}</strong>,
    },
    { key: "origin", label: "Origem", sortBy: "origin", cell: (e) => originText([e.origin], e.matched_b3) },
  ];
  if (context.portfolioName) {
    const name = context.portfolioName;
    columns.push({ key: "portfolio", label: "Carteira", sortBy: "portfolio", cell: (e) => (e.portfolio_id ? (name(e.portfolio_id) ?? "") : "Entre carteiras") });
  }
  return columns;
}

function EntriesTable({ rows, sort, busy, context }: Readonly<{ rows: ContributionEntry[]; sort: SortControl<ContributionEntry>; busy: boolean; context: ItemContext }>) {
  const money = useMoney();
  return (
    <DataTable
      caption="Todos os lançamentos do recorte"
      columns={entryColumns(context, money)}
      rows={rows}
      rowKey={(e) => e.transaction_id}
      empty="Nenhum lançamento com esses filtros nesse período."
      className="contrib-entries"
      sorting={withCount(sort, rows.length)}
      sortBar={false}
      busy={busy}
    />
  );
}

/** "1–50 de 214 · Anterior · Próxima"; com 50 ou menos, nada. */
function Pager({ page, total, onPage }: Readonly<{ page: number; total: number; onPage: (page: number) => void }>) {
  if (total <= CONTRIBUTIONS_PAGE_SIZE) return null;
  const pages = Math.max(1, Math.ceil(total / CONTRIBUTIONS_PAGE_SIZE));
  const first = (page - 1) * CONTRIBUTIONS_PAGE_SIZE + 1;
  const last = Math.min(total, page * CONTRIBUTIONS_PAGE_SIZE);
  return (
    <nav className="contrib-pager" aria-label="Páginas dos aportes">
      <span className="contrib-pager__range">{`${first}–${last} de ${total}`}</span>
      <button type="button" className="btn btn--ghost btn--sm" disabled={page <= 1} onClick={() => onPage(page - 1)}>
        Anterior
      </button>
      <button type="button" className="btn btn--ghost btn--sm" disabled={page >= pages} onClick={() => onPage(page + 1)}>
        Próxima
      </button>
    </nav>
  );
}
