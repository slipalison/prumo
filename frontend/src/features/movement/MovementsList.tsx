import { useCallback, useDeferredValue, useEffect, useMemo, useRef, useState, type ReactNode, type RefObject } from "react";
import type { MarketMovements, MovementRow } from "../../api/movementTypes";
import { HowToRead } from "../../components/HowToRead";
import { InfoTip } from "../../components/InfoTip";
import { Panel } from "../../components/Layout";
import { Segmented, type SegmentedOption } from "../../components/Segmented";
import { ShowMore } from "../../components/ShowMore";
import { SortBar } from "../../components/SortBar";
import { useViewSwapHost, ViewSwapProvider } from "../../components/viewSwap";
import { isoDay } from "../../lib/dates";
import { jumpToSection } from "../../lib/jumpTo";
import { orderKey, type SortSpec } from "../../lib/sort";
import { useMediaQuery } from "../../lib/useMediaQuery";
import { useShowMore } from "../../lib/useShowMore";
import { useSort, useStableOrder } from "../../lib/useSort";
import { filterCounts, filterRows, hasFilters, NO_FILTERS, periodStart, standsOut, type MovementFilters } from "./movementFilter";
import { DAY_SORT, periodSort } from "./movementSort";
import { HOW_MEASURES, HOW_SCALE } from "./movementText";
import { MovementsFilter } from "./MovementsFilter";
import { MovementsTable } from "./MovementsTable";
import { inGroup, leftOutText, listTitle, mineEmptyText, narrowedText, periodRangeText, uncoveredReasons, uncoveredText, type GroupFilter, type PeriodChoice } from "./pageStory";
import "./movements.css";

const PERIODS: ReadonlyArray<SegmentedOption<PeriodChoice>> = [
  { id: "day", label: "No dia" },
  { id: "5", label: "5 pregões" },
  { id: "20", label: "20 pregões" },
];

const SORTS: Record<PeriodChoice, SortSpec<MovementRow>> = { day: DAY_SORT, "5": periodSort("5"), "20": periodSort("20") };

/** Quantos papéis a lista mostra de cada vez. No celular, metade: cada um ocupa duas linhas. */
const LIST_STEP = 30;
const LIST_STEP_NARROW = 15;

/** A lista rolou mais de uma tela para além dos filtros: hora de o caminho de volta aparecer. */
function useFarFrom(ref: RefObject<HTMLElement | null>): boolean {
  const [far, setFar] = useState(false);
  useEffect(() => {
    const target = ref.current;
    if (!target || typeof IntersectionObserver === "undefined") return undefined;
    const observer = new IntersectionObserver(([entry]) => setFar(entry !== undefined && !entry.isIntersecting && entry.boundingClientRect.bottom < 0), { rootMargin: "100% 0px 0px 0px" });
    observer.observe(target);
    return () => observer.disconnect();
  }, [ref]);
  return far;
}

type EmptyProps = Readonly<{ data: MarketMovements & { session: string }; filters: MovementFilters; group: GroupFilter; onFilters: (next: MovementFilters) => void }>;

function EmptyAction({ children, onClick }: Readonly<{ children: ReactNode; onClick: () => void }>) {
  return (
    <button type="button" className="link-btn" onClick={onClick}>
      {children}
    </button>
  );
}

/** Por que a lista está vazia, e a saída: um texto por motivo. */
function EmptyList({ data, filters, group, onFilters }: EmptyProps) {
  const search = filters.search.trim();
  const clear = <EmptyAction onClick={() => onFilters(NO_FILTERS)}>Limpar filtros</EmptyAction>;
  if (search !== "") {
    return (
      <p>
        Nenhum papel com “{search}” entre as ações, units e FIIs desse pregão. {clear}
      </p>
    );
  }
  const onlyMine = !hasFilters({ ...filters, mine: false });
  if (filters.mine && onlyMine && group === "all") {
    return (
      <p>
        {mineEmptyText(data.owned.covered, data.session, data.session_state.today)}{" "}
        <EmptyAction onClick={() => onFilters({ ...filters, everyone: true })}>{data.owned.covered === 1 ? "Ver o ativo" : `Ver os ${data.owned.covered}`}</EmptyAction>
      </p>
    );
  }
  if (hasFilters(filters)) return <p>Nenhum papel com esses filtros. {clear}</p>;
  return (
    <p>
      Nenhum papel se mexeu fora do comum nesse pregão. <EmptyAction onClick={() => onFilters({ ...filters, everyone: true })}>Ver todos</EmptyAction>
    </p>
  );
}

/** "Só os meus": quantos ativos da pessoa são de tipos sem leitura, sempre dito. */
function Uncovered({ uncovered }: Readonly<{ uncovered: MarketMovements["owned"]["uncovered"] }>) {
  const text = uncoveredText(uncovered);
  if (text === null) return null;
  return (
    <p className="movements-list__uncovered">
      {text}
      <InfoTip label="Que ativos ficam fora e por quê">
        {uncoveredReasons(uncovered).map((reason) => (
          <span key={reason} className="movements-list__reason">
            {reason}
          </span>
        ))}
      </InfoTip>
      .
    </p>
  );
}

type NoteProps = Readonly<{ base: readonly MovementRow[]; count: number; filters: MovementFilters; period: PeriodChoice; onAll: () => void }>;

/** O que ficou fora da lista: por leitura, sem filtro nenhum; com filtro, quantos restaram. */
function LeftOut({ base, count, filters, period, onAll }: NoteProps) {
  if (hasFilters({ ...filters, everyone: false })) {
    const everyone = filters.everyone || filters.search.trim() !== "";
    return narrowedText(count, everyone ? base.length : base.filter((row) => standsOut(row, period)).length);
  }
  if (filters.everyone) return null;
  const left = leftOutText(base, period);
  if (left === null) return null;
  return (
    <>
      {left} <EmptyAction onClick={onAll}>Ver todos</EmptyAction>
    </>
  );
}

type MovementsListProps = {
  id: string;
  data: MarketMovements & { session: string };
  group: GroupFilter;
  period: PeriodChoice;
  filters: MovementFilters;
  onPeriod: (period: PeriodChoice) => void;
  onFilters: (filters: MovementFilters) => void;
  busy: boolean;
};

/** Os papéis do pregão: filtros com contagem, a tabela aos poucos e, da segunda tela em diante, o caminho de volta. */
export function MovementsList({ id, data, group, period, filters, onPeriod, onFilters, busy }: Readonly<MovementsListProps>) {
  const controls = useRef<HTMLDivElement>(null);
  const far = useFarFrom(controls);
  const { phase, trigger } = useViewSwapHost();
  const { session, session_state: state } = data;
  const base = useMemo(() => data.rows.filter((row) => inGroup(group, row.group)), [data.rows, group]);
  const counts = useMemo(() => filterCounts(base, filters, period), [base, filters, period]);
  // Digitar na busca não espera a tabela: 617 linhas se refazem depois da tecla.
  const wanted = useDeferredValue(filters);
  const rows = useMemo(() => filterRows(base, wanted, period), [base, wanted, period]);
  const spec = SORTS[period];
  const sort = useSort(spec, { count: base.length });
  const ordered = useStableOrder(rows, (row) => row.symbol, spec, sort.state);
  const everyone = wanted.everyone || wanted.search.trim() !== "";
  const body = useRef<HTMLDivElement>(null);
  const focusItem = useCallback((index: number) => {
    // Sem rolar: a primeira linha nova nasce onde estava o botão que a pediu.
    body.current?.querySelectorAll<HTMLElement>(".movements-table__link")[index]?.focus({ preventScroll: true });
  }, []);
  const narrow = useMediaQuery("(max-width: 640px)");
  const list = useShowMore({
    total: ordered.length,
    step: narrow ? LIST_STEP_NARROW : LIST_STEP,
    resetKey: JSON.stringify([session, group, period, wanted, orderKey(sort.state)]),
    focusItem,
  });
  const title = listTitle({ count: rows.length, filter: group, everyone, mine: wanted.mine, period });
  // O título diz o total; o nome da tabela, quantas dessas linhas ela tem agora.
  const caption = list.shown < list.total ? `${title}: os ${list.shown} primeiros da ordem` : title;
  const setFilters = (next: MovementFilters) => onFilters(next);
  return (
    <Panel
      id={id}
      tabIndex={-1}
      title={title}
      subtitle={
        <>
          {period === "day" ? `Pregão de ${isoDay(session, true)}.` : periodRangeText(periodStart(base, period), session)}{" "}
          <LeftOut base={base} count={rows.length} filters={wanted} period={period} onAll={() => setFilters({ ...filters, everyone: true })} />
        </>
      }
      actions={<Segmented<PeriodChoice> label="Período da lista" options={PERIODS} value={period} onChange={onPeriod} />}
      className="movements-list"
      data-far={far || undefined}
    >
      <HowToRead measures={HOW_MEASURES} scale={HOW_SCALE} />
      <ViewSwapProvider value={trigger}>
        <div ref={controls}>
          <MovementsFilter filters={filters} onChange={setFilters} counts={counts} period={period} owned={data.owned}>
            <SortBar sort={sort} className="movements-filter__sort" />
          </MovementsFilter>
        </div>
      </ViewSwapProvider>
      <div ref={body} className="movements-list__body panel__body" data-swap={phase}>
        <div className="movements-list__pin" aria-hidden={!far || undefined}>
          {far && (
            <div className="movements-list__bar">
              <span>{title}</span>
              <button type="button" className="link-btn" onClick={() => jumpToSection(id)}>
                Voltar aos filtros
              </button>
            </div>
          )}
        </div>
        {rows.length === 0 ? (
          <output className="movements-list__empty">
            <EmptyList data={data} filters={wanted} group={group} onFilters={setFilters} />
          </output>
        ) : (
          <>
            <MovementsTable
              rows={ordered.slice(0, list.shown)}
              session={session}
              today={state.today}
              period={period}
              caption={caption}
              sort={sort}
              busy={busy}
            />
            <ShowMore control={list} />
          </>
        )}
        {filters.mine && <Uncovered uncovered={data.owned.uncovered} />}
      </div>
    </Panel>
  );
}
