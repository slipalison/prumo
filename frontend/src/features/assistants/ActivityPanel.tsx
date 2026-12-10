import { useState } from "react";
import { useUndoAnswers } from "../../api/answers";
import { useAssistantsActivity } from "../../api/assistants";
import type { AccessEntry, ActivityBatch, ActivityCount, ActivityPeriod, ActivityView, AssistantsActivity } from "../../api/assistantsTypes";
import { errorMessage } from "../../api/client";
import { DataTable, type DataColumn } from "../../components/DataTable";
import { IconAlert } from "../../components/icons";
import { Panel } from "../../components/Layout";
import { Segmented } from "../../components/Segmented";
import { Skeleton } from "../../components/Skeleton";
import { TermText } from "../../components/TermText";
import { useToast } from "../../components/toastContext";
import { cx } from "../../lib/cx";
import { useViewChoice } from "../../lib/viewChoice";
import { answersCount, answerValueWord, dayTime, eventPrompt, originLabel, shortDayAtTime, undoCountLabel, undoneResultText } from "../answers/answersStory";
import { studyHref } from "../market/criteriaStory";
import {
  activityTitle,
  clientName,
  EMPTY_ACCESS,
  EMPTY_ANSWERS,
  EMPTY_CHANGES,
  outcomeText,
  periodChip,
  retentionText,
  toolText,
  VIEW_LABEL,
  viewCount,
} from "./assistantsStory";
import { ChangeList } from "./ChangeList";

/*
 * A atividade dos assistentes (designer.md § 3.6; mcp2 § 2.4): três visões
 * (as respostas, por lote, com Desfazer; as mudanças, com Desfazer; e todos os
 * acessos, com as recusas), cada opção com a conta do período, e o período
 * por chips com a conta da visão. Recusa leva o ícone e a palavra: é proteção
 * funcionando, não erro de quem lê.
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
    <li className={cx("answer-history__batch", batch.undone && "is-undone")}>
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

const ACCESS_COLUMNS: DataColumn<AccessEntry>[] = [
  { key: "at", label: "Quando", cell: (entry) => <span className="mcp-activity__when">{dayTime(entry.at)}</span> },
  { key: "client", label: "Assistente", rowHeader: true, cell: (entry) => clientName({ name: entry.client_name }) },
  { key: "tool", label: "O que fez", cell: (entry) => toolText(entry) },
  {
    key: "outcome",
    label: "Resultado",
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

type BodyProps = {
  data: AssistantsActivity;
  view: ActivityView;
  seen: Set<string>;
  undoing: boolean;
  onUndo: (batchId: string) => void;
  onResult: (text: string) => void;
};

const accessKey = (entry: AccessEntry) => `${entry.at}-${entry.tool}-${entry.symbol ?? ""}-${entry.outcome}`;

/** A visão escolhida, com o vazio de cada uma (o que vem, não "nada aqui"). */
function ActivityBody({ data, view, seen, undoing, onUndo, onResult }: Readonly<BodyProps>) {
  if (view === "access") {
    return <DataTable caption="Todos os acessos de assistentes" columns={ACCESS_COLUMNS} rows={data.accesses} rowKey={accessKey} empty={EMPTY_ACCESS} />;
  }
  if (view === "changes") {
    const changes = data.changes ?? [];
    if (changes.length === 0) return <p className="mcp-empty">{EMPTY_CHANGES}</p>;
    return <ChangeList changes={changes} seen={seen} onResult={onResult} />;
  }
  if (data.batches.length === 0) return <p className="mcp-empty">{EMPTY_ANSWERS}</p>;
  return (
    <ol className="answer-history__batches mcp-activity__batches">
      {data.batches.map((batch) => (
        <Batch key={batch.batch_id} batch={batch} busy={undoing} onUndo={onUndo} seen={seen} />
      ))}
    </ol>
  );
}

export function ActivityPanel({ retentionDays }: Readonly<{ retentionDays: number }>) {
  const [view, setView] = useViewChoice<ActivityView>("assistentes.atividade", VIEWS, "answers");
  const [period, setPeriod] = useState<ActivityPeriod>("7d");
  const query = useAssistantsActivity(period, view);
  const undo = useUndoAnswers();
  const toast = useToast();
  const [seen] = useState(() => new Set<string>());
  const [live, setLive] = useState("");
  const data = query.data;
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
      subtitle={retentionText(retentionDays)}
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
      </div>
      {query.isPending && <Skeleton height={140} />}
      {query.isError && (
        <p className="form-error" role="alert">
          Não consegui ler a atividade agora. {errorMessage(query.error)}
        </p>
      )}
      {data && <ActivityBody data={data} view={view} seen={seen} undoing={undo.isPending} onUndo={onUndo} onResult={setLive} />}
      {/* O retorno dos Desfazer, para o leitor de tela: `<output>` é a região viva. */}
      <output className="sr-only">{live}</output>
    </Panel>
  );
}
