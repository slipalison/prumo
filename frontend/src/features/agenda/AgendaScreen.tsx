import { useId, useMemo, useRef, useState, type ReactNode } from "react";
import { useAgenda } from "../../api/agenda";
import type { Agenda, AgendaEvent, AgendaEventType } from "../../api/agendaTypes";
import { errorMessage } from "../../api/client";
import type { AssetClass, Portfolio } from "../../api/types";
import { GlassCard } from "../../components/GlassCard";
import { Grid, Page, PageHeader, Panel } from "../../components/Layout";
import { MagneticButton } from "../../components/MagneticButton";
import { ViewSwap } from "../../components/Reveal";
import { Segmented, type SegmentedOption } from "../../components/Segmented";
import { Skeleton } from "../../components/Skeleton";
import { SortBar } from "../../components/SortBar";
import { CLASS_META } from "../../lib/assetClasses";
import { cx } from "../../lib/cx";
import { MONTH_NAMES } from "../../lib/dates";
import { formatDateTime } from "../../lib/format";
import { staggerIndex } from "../../lib/motion";
import { useMoney } from "../../lib/privacy";
import { effectiveOrder, orderKey, sortRows } from "../../lib/sort";
import { useReorderGlide } from "../../lib/useReorderGlide";
import { useSort, type SortControl } from "../../lib/useSort";
import { useViewChoice } from "../../lib/viewChoice";
import { AgendaEventItem } from "./AgendaEventItem";
import { AGENDA_SORT, groupsByDay } from "./agendaSort";
import { agendaAnswer } from "./agendaStory";
import {
  addMonths,
  aheadRange,
  ALL_TYPES,
  byDay,
  dayHeading,
  dayLong,
  dayMonth,
  EVENT_TYPE_LABEL,
  FILTER_ORDER,
  keyedEvents,
  monthOf,
  monthRange,
  monthTitle,
  passes,
  spanText,
  todayInBrazil,
  type AgendaFilter,
  type YearMonth,
} from "./agendaText";
import { MonthCalendar } from "./MonthCalendar";
import { TermText } from "../../components/TermText";
import type { TermMark } from "../../lib/termPieces";

/** O termo que a resposta do topo apresenta. */
const AGENDA_TERMS: readonly TermMark[] = [
  { word: "datas com", id: "data-com" },
  { word: "data com", id: "data-com" },
];

type View = "timeline" | "calendar";

/**
 * As duas visões da agenda de eventos. As notícias não são uma visão dela (não
 * têm data futura nem os filtros daqui): são a página Agenda › Notícias dos
 * seus ativos.
 */
const VIEWS: SegmentedOption<View>[] = [
  { id: "timeline", label: "Linha do tempo" },
  { id: "calendar", label: "Calendário" },
];

const VIEW_IDS = VIEWS.map((view) => view.id);

/** A escolha entre linha do tempo e calendário, lembrada (`useViewChoice`, chave `<tela>.<painel>`). */
export const AGENDA_VIEW_KEY = "agenda.visao";

/** O período da linha do tempo: abre nos próximos 30 dias (o pedido do dono); "Por mês" anda de mês em mês. */
type Scope = "ahead" | "month";

const SCOPES: SegmentedOption<Scope>[] = [
  { id: "ahead", label: "Próximos 30 dias" },
  { id: "month", label: "Por mês" },
];

const NO_FILTER: AgendaFilter = { types: ALL_TYPES, assetClass: null, assetId: null };

const capitalize = (text: string) => text.charAt(0).toUpperCase() + text.slice(1);

const sameMonth = (a: YearMonth, b: YearMonth) => a.year === b.year && a.month === b.month;

const isNarrowed = (filter: AgendaFilter) =>
  filter.types.size !== ALL_TYPES.size || filter.assetClass !== null || filter.assetId !== null;

/**
 * O que a tela mostra: os próximos 30 dias (a linha do tempo abre assim, com o
 * que passou do mês num recolher) ou um mês inteiro (o calendário, e a linha
 * do tempo em "Por mês").
 */
type Period = { kind: "ahead"; from: string; to: string } | { kind: "month"; month: YearMonth; from: string; to: string };

function periodOf(view: View, scope: Scope, month: YearMonth | null, today: string): Period {
  if (view !== "calendar" && scope === "ahead") return { kind: "ahead", ...aheadRange(today) };
  const shown = month ?? monthOf(today);
  return { kind: "month", month: shown, ...monthRange(shown) };
}

/** Os eventos que a resposta do topo conta: de hoje em diante nos 30 dias; o mês inteiro no mês. */
function counted(events: AgendaEvent[], period: Period, today: string): AgendaEvent[] {
  return period.kind === "ahead" ? events.filter((e) => e.date >= today && e.date <= period.to) : events;
}

const periodPhrase = (period: Period) => (period.kind === "ahead" ? "Nos próximos 30 dias" : `Em ${monthTitle(period.month)}`);

/**
 * A Agenda (`#/agenda`): o que vem para os ativos da carteira. Abre nos
 * próximos 30 dias, em linha do tempo, com a resposta no topo; o calendário e
 * os outros meses ficam a um toque. Filtra por tipo, classe e ativo. Informa;
 * não recomenda.
 */
export function AgendaScreen({ portfolio }: Readonly<{ portfolio: Portfolio }>) {
  const money = useMoney();
  const [view, setView] = useViewChoice<View>(AGENDA_VIEW_KEY, VIEW_IDS, "timeline");
  // Não é lembrado: a Agenda sempre abre no que vem.
  const [scope, setScope] = useState<Scope>("ahead");
  // `null`: o mês de hoje (segue o "hoje" do servidor).
  const [month, setMonth] = useState<YearMonth | null>(null);
  const [filter, setFilter] = useState<AgendaFilter>(NO_FILTER);
  // O "hoje" que vale é o do servidor (Brasília): se o relógio daqui discorda, a consulta segue o dele.
  const [today, setToday] = useState(todayInBrazil);
  const period = periodOf(view, scope, month, today);
  const agenda = useAgenda(period.from, period.to);
  const serverToday = agenda.data?.today;
  if (serverToday !== undefined && serverToday !== today) setToday(serverToday);

  const shown = useMemo(() => agenda.data?.events.filter((e) => passes(e, filter)) ?? [], [agenda.data, filter]);
  const answer = agenda.data ? agendaAnswer(counted(shown, period, today), periodPhrase(period), money, isNarrowed(filter)) : undefined;
  // A primeira "data com" da resposta ganha a explicação no lugar (o chip e o selo são botões e valores: não levam a marca).
  const summary = answer === undefined ? undefined : <TermText text={answer} marks={AGENDA_TERMS} />;

  return (
    <Page className="agenda">
      <PageHeader
        title="O que vem para os seus ativos?"
        summary={summary}
        infoLabel="Sobre a Agenda"
        info={
          <>
            Só os ativos da sua carteira: data com e pagamento dos proventos (o líquido, como na Renda), o provento anunciado
            fora do padrão, o resultado entregue à CVM, fatos relevantes, comunicados e avisos, e os dias sem pregão da B3. As
            manchetes desses ativos estão na página ao lado, Notícias dos seus ativos. Informa, não recomenda.
          </>
        }
        // As duas visões trocam a tela inteira (no calendário são dois painéis): o seletor fica no topo dela.
        actions={<Segmented label="Como ver a agenda" options={VIEWS} value={view} onChange={setView} />}
      />

      {agenda.isPending && <Skeleton height={240} radius={22} />}
      {agenda.isError && (
        <GlassCard as="section" className="state-card" role="alert">
          <h2 className="state-card__title">Não consegui carregar a agenda</h2>
          <p className="state-card__text">{errorMessage(agenda.error)}</p>
          <MagneticButton onClick={() => void agenda.refetch()}>Tentar de novo</MagneticButton>
        </GlassCard>
      )}
      {agenda.data && (
        <Loaded
          agenda={agenda.data}
          events={shown}
          portfolio={portfolio}
          filter={filter}
          onFilter={setFilter}
          view={view}
          period={period}
          today={today}
          busy={agenda.isPlaceholderData}
          nav={<PeriodNav view={view} scope={scope} onScope={setScope} month={month} today={today} onMonth={setMonth} />}
        />
      )}
    </Page>
  );
}

type PeriodNavProps = {
  view: View;
  scope: Scope;
  onScope: (scope: Scope) => void;
  month: YearMonth | null;
  today: string;
  onMonth: (month: YearMonth | null) => void;
};

/**
 * A troca de período, no canto de ações do painel. Na linha do tempo, o
 * `Segmented` "Próximos 30 dias / Por mês"; por mês (e no calendário), ‹ ›
 * andam de mês em mês (cada seta diz para onde vai) e "Voltar para hoje"
 * aparece fora do mês de hoje.
 */
function PeriodNav({ view, scope, onScope, month, today, onMonth }: Readonly<PeriodNavProps>) {
  const current = monthOf(today);
  const base = month ?? current;
  const previous = addMonths(base, -1);
  const next = addMonths(base, 1);
  const byMonth = view === "calendar" || scope === "month";
  return (
    <div className="agenda-period">
      {view === "timeline" && <Segmented label="Período da linha do tempo" options={SCOPES} value={scope} onChange={onScope} />}
      {byMonth && (
        <nav className="agenda-period__months" aria-label="Mês da agenda">
          {!sameMonth(base, current) && (
            <button type="button" className="link-btn" onClick={() => onMonth(null)}>
              Voltar para hoje
            </button>
          )}
          <button
            type="button"
            className="icon-btn"
            aria-label={`Ver ${monthTitle(previous)}`}
            title={capitalize(monthTitle(previous))}
            onClick={() => onMonth(previous)}
          >
            ‹
          </button>
          <button
            type="button"
            className="icon-btn"
            aria-label={`Ver ${monthTitle(next)}`}
            title={capitalize(monthTitle(next))}
            onClick={() => onMonth(next)}
          >
            ›
          </button>
        </nav>
      )}
    </div>
  );
}

type LoadedProps = {
  agenda: Agenda;
  /** Os eventos do período que passam no filtro. */
  events: AgendaEvent[];
  portfolio: Portfolio;
  filter: AgendaFilter;
  onFilter: (filter: AgendaFilter) => void;
  view: View;
  period: Period;
  today: string;
  /** O período mudou e a consulta nova ainda não chegou: o anterior fica, apagado. */
  busy: boolean;
  nav: ReactNode;
};

function Loaded({ agenda, events, portfolio, filter, onFilter, view, period, today, busy, nav }: Readonly<LoadedProps>) {
  // Quantos há de cada tipo no período da resposta do topo (nos 30 dias, de hoje em diante): o chip e a frase contam igual.
  const counts = useMemo(() => {
    const byType = new Map<AgendaEventType, number>();
    const others = { ...filter, types: ALL_TYPES };
    for (const event of counted(agenda.events.filter((e) => passes(e, others)), period, today)) {
      byType.set(event.type, (byType.get(event.type) ?? 0) + 1);
    }
    return byType;
  }, [agenda.events, filter, period, today]);
  const beyondCalendar = agenda.calendar_until !== null && Number(period.to.slice(0, 4)) > agenda.calendar_until;
  const title = (
    <span aria-live="polite">{period.kind === "ahead" ? "Próximos 30 dias" : capitalize(monthTitle(period.month))}</span>
  );
  // Uma ordem para a linha do tempo e para a lista do dia no Calendário. Conta o período sem filtro: o controle não pisca ao filtrar.
  const sort = useSort(AGENDA_SORT, { count: agenda.events.length });

  return (
    <>
      <AgendaFilters
        portfolio={portfolio}
        filter={filter}
        onFilter={onFilter}
        counts={counts}
        sortBar={<SortBar sort={sort} className="agenda-filters__sort" />}
      />
      {beyondCalendar && (
        <p className="field__hint agenda-note">
          O calendário de pregões da B3 está cadastrado até {agenda.calendar_until}: os dias sem pregão deste período ainda não
          aparecem.
        </p>
      )}
      {/* Trocar de visão remonta o conteúdo (ele entra com a transição de troca, em vez do
          corte seco); trocar de período remonta só o corpo do painel, para o foco ficar no ‹ ›. */}
      <ViewSwap view={view}>
      {view === "calendar" && period.kind === "month" ? (
        <CalendarView agenda={agenda} events={events} month={period.month} today={today} title={title} nav={nav} busy={busy} sort={sort} />
      ) : (
        <Panel
          title={title}
          subtitle={period.kind === "ahead" ? capitalize(spanText(today, period.to)) : undefined}
          info={<Freshness agenda={agenda} />}
          infoLabel="De onde vêm os documentos"
          actions={nav}
          className="agenda-timeline"
          aria-busy={busy}
        >
          <ViewSwap view={periodKey(period)}>
            {period.kind === "ahead" ? (
              <AheadTimeline events={events} today={today} to={period.to} narrowed={isNarrowed(filter)} sort={sort} />
            ) : (
              <MonthTimeline events={events} today={today} month={period.month} sort={sort} />
            )}
          </ViewSwap>
        </Panel>
      )}
      </ViewSwap>
    </>
  );
}

/** A chave do período, para a troca: "ahead" ou "2026-12". */
function periodKey(period: Period): string {
  return period.kind === "month" ? `${period.month.year}-${period.month.month}` : "ahead";
}

/** Quando cada fonte foi conferida, no ⓘ. */
function Freshness({ agenda }: Readonly<{ agenda: Agenda }>) {
  const { cvm_documents: cvm, fund_documents: funds } = agenda.updated;
  return (
    <>
      Os documentos das companhias vêm dos dados abertos da CVM, que os atualiza uma vez por semana
      {cvm ? ` (conferidos em ${formatDateTime(cvm)})` : ""}; os dos FIIs, do Fundos.NET, conferido uma vez por dia
      {funds ? ` (em ${formatDateTime(funds)})` : ""}. O resultado é a data em que o ITR ou a DFP chegou à CVM.
    </>
  );
}

type FiltersProps = {
  portfolio: Portfolio;
  filter: AgendaFilter;
  onFilter: (filter: AgendaFilter) => void;
  counts: Map<AgendaEventType, number>;
  /** O "Ordenar por", no fim da linha dos filtros. */
  sortBar: ReactNode;
};

function AgendaFilters({ portfolio, filter, onFilter, counts, sortBar }: Readonly<FiltersProps>) {
  const ids = { types: useId(), cls: useId(), asset: useId() };
  const classes = useMemo(
    () => [...new Set(portfolio.assets.map((a) => a.asset_class))].sort((a, b) => CLASS_META[a].label.localeCompare(CLASS_META[b].label)),
    [portfolio.assets],
  );
  const assets = useMemo(
    () =>
      portfolio.assets
        .filter((a) => filter.assetClass === null || a.asset_class === filter.assetClass)
        .map((a) => ({ id: a.id, label: a.symbol ?? a.display_name }))
        .sort((a, b) => a.label.localeCompare(b.label)),
    [portfolio.assets, filter.assetClass],
  );
  const toggle = (type: AgendaEventType) => {
    const next = new Set(filter.types);
    if (next.has(type)) next.delete(type);
    else next.add(type);
    onFilter({ ...filter, types: next });
  };

  return (
    <section className="agenda-filters" aria-label="Filtros da agenda">
      <div className="agenda-filters__types">
        <span id={ids.types} className="field__label">
          Tipo de evento
        </span>
        <fieldset className="chips" aria-labelledby={ids.types}>
          {FILTER_ORDER.map((type) => (
            <button
              key={type}
              type="button"
              className={cx("chip", "agenda-chip", `agenda-chip--${type}`, filter.types.has(type) && "is-active")}
              aria-pressed={filter.types.has(type)}
              onClick={() => toggle(type)}
            >
              <span className="chip__dot" aria-hidden="true" />
              {EVENT_TYPE_LABEL[type]}
              <span className="agenda-chip__count">{counts.get(type) ?? 0}</span>
            </button>
          ))}
        </fieldset>
      </div>
      <div className="agenda-filters__selects">
        <div className="field">
          <label htmlFor={ids.cls} className="field__label">
            Classe
          </label>
          <select
            id={ids.cls}
            className="text-input"
            value={filter.assetClass ?? ""}
            onChange={(event) => onFilter({ ...filter, assetClass: (event.target.value || null) as AssetClass | null, assetId: null })}
          >
            <option value="">Todas</option>
            {classes.map((cls) => (
              <option key={cls} value={cls}>
                {CLASS_META[cls].label}
              </option>
            ))}
          </select>
        </div>
        <div className="field">
          <label htmlFor={ids.asset} className="field__label">
            Ativo
          </label>
          <select
            id={ids.asset}
            className="text-input"
            value={filter.assetId ?? ""}
            onChange={(event) => onFilter({ ...filter, assetId: event.target.value || null })}
          >
            <option value="">Todos</option>
            {assets.map((asset) => (
              <option key={asset.id} value={asset.id}>
                {asset.label}
              </option>
            ))}
          </select>
        </div>
        {isNarrowed(filter) && (
          <button type="button" className="link-btn" onClick={() => onFilter(NO_FILTER)}>
            Limpar filtros
          </button>
        )}
        {sortBar}
      </div>
    </section>
  );
}

/** Um dia da linha do tempo: o nome do dia, a etiqueta de hoje e as linhas. */
function Day({ day, list, today, index = 0 }: Readonly<{ day: string; list: AgendaEvent[]; today: string; index?: number }>) {
  return (
    // Os dias entram em cascata, de cima para baixo (`.m-enter`; do nono em diante, juntos).
    <li className={cx("agenda-day", "m-enter", day < today && "is-past", day === today && "is-today")} style={staggerIndex(index)}>
      <h3 className="agenda-day__title">
        <time dateTime={day}>{capitalize(dayHeading(day))}</time>
        {day === today && <span className="agenda-day__today">hoje</span>}
      </h3>
      {list.length === 0 ? (
        <p className="field__hint agenda-day__empty">Nada hoje.</p>
      ) : (
        <ul className="agenda-list">
          {keyedEvents(list).map(({ key, event }) => (
            <AgendaEventItem key={key} event={event} past={day < today} />
          ))}
        </ul>
      )}
    </li>
  );
}

const eventCount = (n: number) => `${n} ${n === 1 ? "evento" : "eventos"}`;

type EventListProps = {
  events: AgendaEvent[];
  today: string;
  /** Sem os dias (ordem por Ativo, Tipo ou Valor): cada linha leva a data. */
  dated: boolean;
  sort: SortControl<AgendaEvent>;
};

/** Os eventos numa lista só, já na ordem; desliza quando a pessoa troca a ordem. */
function EventList({ events, today, dated, sort }: Readonly<EventListProps>) {
  const ref = useRef<HTMLUListElement>(null);
  useReorderGlide(ref, AGENDA_SORT.id, orderKey(sort.order));
  return (
    <ul ref={ref} className="agenda-list">
      {keyedEvents(events, dated).map(({ key, event }) => (
        <AgendaEventItem key={key} rowKey={key} event={event} past={event.date < today} datedFrom={dated ? today : undefined} />
      ))}
    </ul>
  );
}

/** Os dias na ordem da Data: do mais próximo ao mais distante, ou o inverso. */
const inOrder = <T,>(days: T[], sort: SortControl<AgendaEvent>) =>
  effectiveOrder(AGENDA_SORT, sort.state)?.dir === "desc" ? [...days].reverse() : days;

type AheadTimelineProps = {
  events: AgendaEvent[];
  today: string;
  to: string;
  narrowed: boolean;
  sort: SortControl<AgendaEvent>;
};

/**
 * Os próximos 30 dias: hoje no topo (sempre, mesmo sem evento: é o "você está
 * aqui") e os dias que vêm em ordem. O que já passou neste mês fica à vista,
 * depois, num bloco com título e a contagem: a resposta da tela (o que vem)
 * continua primeiro, e nada fica recolhido (docs/design.md, "Recolher, cortar
 * ou apagar conta como tirar").
 */
function AheadTimeline({ events, today, to, narrowed, sort }: Readonly<AheadTimelineProps>) {
  const days = [...byDay(events).entries()];
  const past = days.filter(([day]) => day < today);
  const coming = days.filter(([day]) => day > today && day <= to);
  const todays = days.find(([day]) => day === today)?.[1] ?? [];
  const pastEvents = past.reduce((sum, [, list]) => sum + list.length, 0);
  const monthName = MONTH_NAMES[monthOf(today).month - 1];
  const byDate = groupsByDay(effectiveOrder(AGENDA_SORT, sort.state)?.by);
  // Por Data, hoje abre a lista (no inverso, fecha: cai no lugar dele no tempo).
  const dated: [string, AgendaEvent[]][] = inOrder([[today, todays], ...coming], sort);

  return (
    <>
      {byDate ? (
        <ol className="agenda-days">
          {dated.map(([day, list], index) => (
            <Day key={day} day={day} list={list} today={today} index={index} />
          ))}
        </ol>
      ) : (
        <EventList events={sortRows([...todays, ...coming.flatMap(([, list]) => list)], AGENDA_SORT, sort.state)} today={today} dated sort={sort} />
      )}
      {coming.length === 0 && (
        <p className="field__hint agenda-note">
          Nada mais até {dayMonth(to)}
          {narrowed ? " com esses filtros" : ""}.
        </p>
      )}
      {past.length > 0 && (
        <section className="agenda-past" aria-label={`Antes de hoje em ${monthName}`}>
          <h3 className="section-title agenda-past__title">
            Antes de hoje em {monthName} <span className="agenda-past__count">· {eventCount(pastEvents)}</span>
          </h3>
          {byDate ? (
            <ol className="agenda-days">
              {inOrder(past, sort).map(([day, list], index) => (
                <Day key={day} day={day} list={list} today={today} index={index} />
              ))}
            </ol>
          ) : (
            <EventList events={sortRows(past.flatMap(([, list]) => list), AGENDA_SORT, sort.state)} today={today} dated sort={sort} />
          )}
        </section>
      )}
    </>
  );
}

/**
 * Um mês inteiro, na ordem, com os dias que passaram mais apagados. Hoje
 * aparece quando é deste mês, mesmo sem evento.
 */
function MonthTimeline({ events, today, month, sort }: Readonly<{ events: AgendaEvent[]; today: string; month: YearMonth; sort: SortControl<AgendaEvent> }>) {
  const grouped = byDay(events);
  if (grouped.size === 0) return <p className="field__hint">Nada na agenda de {monthTitle(month)} com esses filtros.</p>;
  if (!groupsByDay(effectiveOrder(AGENDA_SORT, sort.state)?.by)) {
    return <EventList events={sortRows(events, AGENDA_SORT, sort.state)} today={today} dated sort={sort} />;
  }
  const { from, to } = monthRange(month);
  if (today >= from && today <= to && !grouped.has(today)) grouped.set(today, []);
  const days = inOrder([...grouped.entries()].sort(([a], [b]) => a.localeCompare(b)), sort);
  return (
    <ol className="agenda-days">
      {days.map(([day, list], index) => (
        <Day key={day} day={day} list={list} today={today} index={index} />
      ))}
    </ol>
  );
}

type CalendarViewProps = {
  agenda: Agenda;
  events: AgendaEvent[];
  month: YearMonth;
  today: string;
  title: ReactNode;
  nav: ReactNode;
  busy: boolean;
  sort: SortControl<AgendaEvent>;
};

function CalendarView({ agenda, events, month, today, title, nav, busy, sort }: Readonly<CalendarViewProps>) {
  const days = useMemo(() => byDay(events), [events]);
  const { from, to } = monthRange(month);
  const fallback = today >= from && today <= to ? today : ([...days.keys()][0] ?? from);
  const [picked, setPicked] = useState<string | null>(null);
  const selected = picked && picked >= from && picked <= to ? picked : fallback;
  // Dentro de um dia, Data não muda nada; Ativo, Tipo e Valor ordenam.
  const list = sortRows(days.get(selected) ?? [], AGENDA_SORT, sort.state);

  return (
    <Grid cols="main-aside" className="agenda-calendar-grid" alignStart>
      <Panel title={title} info={<Freshness agenda={agenda} />} infoLabel="De onde vêm os documentos" actions={nav} className="agenda-calendar-panel" aria-busy={busy}>
        {/* O mês novo entra acendendo semana a semana; o ‹ › (no cabeçalho) fica com o foco. */}
        <ViewSwap view={`${month.year}-${month.month}`}>
          <MonthCalendar month={month} days={days} today={today} selected={selected} onSelect={setPicked} />
        </ViewSwap>
      </Panel>
      <Panel title={capitalize(dayLong(selected))} className="agenda-day-panel" aria-live="polite">
        {list.length === 0 ? (
          <p className="field__hint">Nada neste dia com esses filtros.</p>
        ) : (
          <EventList events={list} today={today} dated={false} sort={sort} />
        )}
      </Panel>
    </Grid>
  );
}
