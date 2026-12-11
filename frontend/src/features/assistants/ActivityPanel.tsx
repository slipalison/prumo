import { useRef, useState } from "react";
import { useUndoAnswers } from "../../api/answers";
import { useAssistantsActivity } from "../../api/assistants";
import type { AccessEntry, ActivityBatch, ActivityCount, ActivityPeriod, ActivityView, AssistantChange, AssistantsActivity } from "../../api/assistantsTypes";
import { errorMessage } from "../../api/client";
import { DataTable, type DataColumn } from "../../components/DataTable";
import { IconAlert } from "../../components/icons";
import { Panel } from "../../components/Layout";
import { Segmented } from "../../components/Segmented";
import { Skeleton } from "../../components/Skeleton";
import { SortBar } from "../../components/SortBar";
import { TermText } from "../../components/TermText";
import { useToast } from "../../components/toastContext";
import { cx } from "../../lib/cx";
import { effectiveOrder, orderKey, orderParams } from "../../lib/sort";
import { useReorderGlide } from "../../lib/useReorderGlide";
import { useServerSort, useSort, withCount, type ServerSortQuery, type SortControl } from "../../lib/useSort";
import { useViewChoice } from "../../lib/viewChoice";
import { answersCount, answerValueWord, dayTime, eventPrompt, originLabel, shortDayAtTime, undoCountLabel, undoneResultText } from "../answers/answersStory";
import { studyHref } from "../market/criteriaStory";
import {
  activityCut,
  activityTitle,
  clientName,
  EMPTY_ACCESS,
  EMPTY_ANSWERS,
  EMPTY_CHANGES,
  outcomeText,
  periodChip,
  retentionText,
  toolText,
  unfilteredRows,
  VIEW_LABEL,
  viewCount,
} from "./assistantsStory";
import { ACCESS_SORT, ANSWERS_SORT, CHANGES_SORT } from "./assistantsSort";
import { ChangeList } from "./ChangeList";

/*
 * A atividade dos assistentes (designer.md § 3.6; mcp2 § 2.4): três visões
 * (as respostas, por lote, com Desfazer; as mudanças, com Desfazer; e todos os
 * acessos, com as recusas), cada opção com a conta do período, e o período
 * por chips com a conta da visão. Recusa leva o ícone e a palavra: é proteção
 * funcionando, não erro de quem lê.
 *
 * Cada visão tem teto e ordena no servidor, antes do corte (docs/design.md,
 * "Ordenar tabelas e listas"): o "Ordenar por" fecha a linha do período, a
 * lista de agora fica um tom abaixo até a nova chegar, e o subtítulo diz o
 * recorte que a ordem escolheu.
 */

const PERIODS = ["7d", "30d", "all"] as const satisfies readonly ActivityPeriod[];
const VIEWS = ["answers", "changes", "access"] as const satisfies readonly ActivityView[];

/** "Mudanças · 11": o nome e a conta (num tom de peso abaixo); sem o dado ainda, só o nome. */
function ViewLabel({ view, count }: Readonly<{ view: ActivityView; count: ActivityCount | undefined }>) {
  if (!count) return <>{VIEW_LABEL[view]}</>;
  return (
    <>
      {VIEW_LABEL[view]}
      <span className="mcp-view__count"> · {viewCount(count, view)}</span>
    </>
  );
}

type BatchProps = { batch: ActivityBatch; busy: boolean; onUndo: (batchId: string) => void; seen: Set<string> };

function Batch({ batch, busy, onUndo, seen }: Readonly<BatchProps>) {
  const redo = batch.undo_batch_id;
  return (
    <li data-key={batch.batch_id} className={cx("answer-history__batch", batch.undone && "is-undone")}>
      <p className="answer-history__head">
        <span className="answer-history__when">{dayTime(batch.at)}</span>
        <span className="auto-answer__tag">
          <TermText seen={seen}>{originLabel("mcp", batch.client_name)}</TermText>
        </span>
        <a className="link-btn mcp-activity__asset" href={studyHref(batch.symbol)}>
          {batch.symbol}
        </a>
        <span className="answer-history__meta">{answersCount(batch.count)}</span>
        {batch.undone && <span className="answer-history__meta">desfeito</span>}
        {!batch.undone && (
          <button type="button" className="link-btn answer-history__action" disabled={busy} onClick={() => onUndo(batch.batch_id)}>
            {undoCountLabel(batch.count)}
            <span className="sr-only"> de {batch.symbol}</span>
          </button>
        )}
        {batch.undone && redo && (
          <button type="button" className="link-btn answer-history__action" disabled={busy} onClick={() => onUndo(redo)}>
            Refazer<span className="sr-only"> as respostas de {batch.symbol} de {shortDayAtTime(batch.at)}</span>
          </button>
        )}
      </p>
      <ul className="answer-history__changes">
        {batch.events.map((event) => (
          <li key={event.id} className={cx("answer-history__change", event.undone && "is-undone")}>
            {eventPrompt(event)}: {answerValueWord(event.before)} → <b>{answerValueWord(event.after)}</b>
          </li>
        ))}
      </ul>
    </li>
  );
}

// "O que fez" não ordena: a frase é montada aqui, e o servidor não a tem. O ativo citado nela é campo do "Ordenar por".
const ACCESS_COLUMNS: DataColumn<AccessEntry>[] = [
  { key: "at", label: "Quando", sortBy: "at", cell: (entry) => <span className="mcp-activity__when">{dayTime(entry.at)}</span> },
  { key: "client", label: "Assistente", rowHeader: true, sortBy: "client", cell: (entry) => clientName({ name: entry.client_name }) },
  { key: "tool", label: "O que fez", cell: (entry) => toolText(entry) },
  {
    key: "outcome",
    label: "Resultado",
    sortBy: "outcome",
    cell: (entry) =>
      entry.outcome === "ok" ? (
        outcomeText(entry)
      ) : (
        <span className="mcp-activity__refused">
          <IconAlert width={14} height={14} aria-hidden="true" />
          {outcomeText(entry)}
        </span>
      ),
  },
];

const accessKey = (entry: AccessEntry) => `${entry.at}-${entry.tool}-${entry.symbol ?? ""}-${entry.outcome}`;

type BatchListProps = {
  batches: readonly ActivityBatch[];
  sort: SortControl<ActivityBatch>;
  busy: boolean;
  seen: Set<string>;
  undoing: boolean;
  onUndo: (batchId: string) => void;
};

/** Os lotes na ordem que o servidor mandou; ao reordenar, deslizam para o lugar novo. */
function BatchList({ batches, sort, busy, seen, undoing, onUndo }: Readonly<BatchListProps>) {
  const list = useRef<HTMLOListElement>(null);
  useReorderGlide(list, sort.enabled ? sort.spec.id : "", `${orderKey(sort.displayed)}#${batches.map((b) => b.batch_id).join(",")}`);
  return (
    <ol ref={list} className="answer-history__batches mcp-activity__batches sort-list" aria-busy={busy || undefined}>
      {batches.map((batch) => (
        <Batch key={batch.batch_id} batch={batch} busy={undoing} onUndo={onUndo} seen={seen} />
      ))}
    </ol>
  );
}

/** As três ordens, uma por visão (cada uma lembrada à parte). */
type Sorts = { answers: SortControl<ActivityBatch>; changes: SortControl<AssistantChange>; access: SortControl<AccessEntry> };

type BodyProps = {
  data: AssistantsActivity;
  view: ActivityView;
  sorts: Sorts;
  /** A lista nova (outro período, outra ordem) ainda não chegou: a de agora fica, um tom abaixo. */
  busy: boolean;
  seen: Set<string>;
  undoing: boolean;
  onUndo: (batchId: string) => void;
  onResult: (text: string) => void;
};

/** A visão escolhida, com o vazio de cada uma (o que vem, não "nada aqui"). */
function ActivityBody({ data, view, sorts, busy, seen, undoing, onUndo, onResult }: Readonly<BodyProps>) {
  if (view === "access") {
    return (
      <DataTable
        caption="Todos os acessos de assistentes"
        columns={ACCESS_COLUMNS}
        rows={data.accesses}
        rowKey={accessKey}
        empty={EMPTY_ACCESS}
        sorting={sorts.access}
        sortBar={false}
        busy={busy}
      />
    );
  }
  if (view === "changes") {
    const changes = data.changes ?? [];
    if (changes.length === 0) return <p className="mcp-empty">{EMPTY_CHANGES}</p>;
    return <ChangeList changes={changes} sort={sorts.changes} busy={busy} seen={seen} onResult={onResult} />;
  }
  if (data.batches.length === 0) return <p className="mcp-empty">{EMPTY_ANSWERS}</p>;
  return <BatchList batches={data.batches} sort={sorts.answers} busy={busy} seen={seen} undoing={undoing} onUndo={onUndo} />;
}

/** Quantas linhas a visão trouxe (no teto, o teto). */
function shownOf(data: AssistantsActivity, view: ActivityView): number {
  if (view === "access") return data.accesses.length;
  return view === "changes" ? (data.changes ?? []).length : data.batches.length;
}

/** A consulta, para a ordem de uma visão que não está na tela: nada chega nem falha para ela. */
const IDLE: ServerSortQuery = { isSuccess: false, isError: false, isPlaceholderData: false };

/** A consulta que a ordem da visão `of` acompanha: a de verdade só quando ela é a da tela; senão, `IDLE`. */
function queryFor(of: ActivityView, view: ActivityView, query: ServerSortQuery): ServerSortQuery {
  return of === view ? query : IDLE;
}

export function ActivityPanel({ retentionDays }: Readonly<{ retentionDays: number }>) {
  const [view, setView] = useViewChoice<ActivityView>("assistentes.atividade", VIEWS, "answers");
  const [period, setPeriod] = useState<ActivityPeriod>("7d");
  // Uma ordem por visão; quem habilita é a lista que chegou (duas linhas ou mais no período).
  const answersOrder = useSort(ANSWERS_SORT, { count: 0, server: true });
  const changesOrder = useSort(CHANGES_SORT, { count: 0, server: true });
  const accessOrder = useSort(ACCESS_SORT, { count: 0, server: true });
  const requested = { answers: answersOrder, changes: changesOrder, access: accessOrder }[view];
  const orders = {
    answers: orderParams(ANSWERS_SORT, answersOrder.state),
    changes: orderParams(CHANGES_SORT, changesOrder.state),
    access: orderParams(ACCESS_SORT, accessOrder.state),
  };
  const order = orders[view];
  const query = useAssistantsActivity(period, view, order);
  useServerSort(answersOrder, queryFor("answers", view, query));
  useServerSort(changesOrder, queryFor("changes", view, query));
  useServerSort(accessOrder, queryFor("access", view, query));
  // A ordem que falha não tira a lista da tela: fica a última que chegou.
  const [lastData, setLastData] = useState(query.data);
  if (query.data && query.data !== lastData) setLastData(query.data);
  const data = query.data ?? (requested.pending ? lastData : undefined);
  // Trocar de visão: até a lista dela chegar, o esqueleto (a de outra visão não diz nada desta).
  const current = data?.view === view ? data : undefined;
  const shown = current ? shownOf(current, view) : 0;
  // O período é filtro: o "Ordenar por" conta a visão em todo o período guardado.
  const rows = current ? unfilteredRows(current.counts.all, view) : 0;
  const sorts: Sorts = {
    answers: withCount(answersOrder, view === "answers" ? rows : 0),
    changes: withCount(changesOrder, view === "changes" ? rows : 0),
    access: withCount(accessOrder, view === "access" ? rows : 0),
  };
  // O recorte é o da lista na tela (a ordem que chegou), não o da que foi pedida.
  const displayedOrders = {
    answers: effectiveOrder(ANSWERS_SORT, answersOrder.displayed),
    changes: effectiveOrder(CHANGES_SORT, changesOrder.displayed),
    access: effectiveOrder(ACCESS_SORT, accessOrder.displayed),
  };
  const displayed = displayedOrders[view];
  const cut = current && displayed ? activityCut(view, displayed, shown) : null;
  const undo = useUndoAnswers();
  const toast = useToast();
  const [seen] = useState(() => new Set<string>());
  const [live, setLive] = useState("");
  const count = data?.counts[period];
  const onUndo = (batchId: string) =>
    undo.mutate(
      { batch_id: batchId },
      {
        onSuccess: (result) => setLive(undoneResultText(result.undone, result.skipped)),
        onError: (error) => toast({ tone: "error", message: errorMessage(error) }),
      },
    );

  return (
    <Panel
      title={count ? activityTitle(count, period, view) : "Atividade dos assistentes"}
      subtitle={cut ? `${cut}. ${retentionText(retentionDays)}` : retentionText(retentionDays)}
      className="mcp-activity"
    >
      <div className="mcp-activity__controls">
        <Segmented label="O que mostrar" options={VIEWS.map((id) => ({ id, label: <ViewLabel view={id} count={count} /> }))} value={view} onChange={setView} />
        <fieldset className="chips" aria-label="Período">
          {PERIODS.map((p) => (
            <button key={p} type="button" className={cx("chip", "chip--quick", p === period && "is-active")} aria-pressed={p === period} onClick={() => setPeriod(p)}>
              {periodChip(p, data?.counts[p] ?? null, view)}
            </button>
          ))}
        </fieldset>
        {/* O "Ordenar por" da visão na tela, no fim da linha do período. */}
        {view === "answers" && <SortBar sort={sorts.answers} />}
        {view === "changes" && <SortBar sort={sorts.changes} />}
        {view === "access" && <SortBar sort={sorts.access} />}
      </div>
      {(query.isPending || (data !== undefined && current === undefined)) && <Skeleton height={140} />}
      {query.isError && !requested.pending && (
        <p className="form-error" role="alert">
          Não consegui ler a atividade agora. {errorMessage(query.error)}
        </p>
      )}
      {current && (
        <ActivityBody
          data={current}
          view={view}
          sorts={sorts}
          busy={query.isPlaceholderData}
          seen={seen}
          undoing={undo.isPending}
          onUndo={onUndo}
          onResult={setLive}
        />
      )}
      {/* O retorno dos Desfazer, para o leitor de tela: `<output>` é a região viva. */}
      <output className="sr-only">{live}</output>
    </Panel>
  );
}
