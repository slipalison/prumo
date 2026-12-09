import { useState } from "react";
import { useUndoAnswers } from "../../api/answers";
import { useAssistantsActivity } from "../../api/assistants";
import type { AccessEntry, ActivityBatch, ActivityPeriod, ActivityView } from "../../api/assistantsTypes";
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
import { activityTitle, clientName, NO_ACTIVITY, outcomeText, periodChip, retentionText, toolText } from "./assistantsStory";

/*
 * A atividade dos assistentes (designer.md § 3.6; design-engineer.md § 7.4):
 * duas visões do mesmo dado (as respostas, por lote, com Desfazer; e todos os
 * acessos, com as recusas) e o período por chips com a conta. Recusa leva o
 * ícone e a palavra: é proteção funcionando, não erro de quem lê.
 */

const PERIODS = ["7d", "30d", "all"] as const satisfies readonly ActivityPeriod[];
const VIEWS = ["answers", "access"] as const satisfies readonly ActivityView[];
const NO_COUNT = { answers: 0, assets: 0, accesses: 0 };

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
        <Segmented
          label="O que mostrar"
          options={[
            { id: "answers", label: "Respostas" },
            { id: "access", label: "Todos os acessos" },
          ]}
          value={view}
          onChange={setView}
        />
        <div className="chips" role="group" aria-label="Período">
          {PERIODS.map((p) => (
            <button key={p} type="button" className={cx("chip", "chip--quick", p === period && "is-active")} aria-pressed={p === period} onClick={() => setPeriod(p)}>
              {periodChip(p, data?.counts[p] ?? NO_COUNT, view)}
            </button>
          ))}
        </div>
      </div>
      {query.isPending && <Skeleton height={140} />}
      {query.isError && (
        <p className="form-error" role="alert">
          Não consegui ler a atividade agora. {errorMessage(query.error)}
        </p>
      )}
      {data && view === "answers" && data.batches.length === 0 && <p className="mcp-empty">{NO_ACTIVITY}</p>}
      {data && view === "answers" && data.batches.length > 0 && (
        <ol className="answer-history__batches mcp-activity__batches">
          {data.batches.map((batch) => (
            <Batch key={batch.batch_id} batch={batch} busy={undo.isPending} onUndo={onUndo} seen={seen} />
          ))}
        </ol>
      )}
      {data && view === "access" && (
        <DataTable
          caption="Todos os acessos de assistentes"
          columns={ACCESS_COLUMNS}
          rows={data.accesses}
          rowKey={(entry) => `${entry.at}-${entry.tool}-${entry.symbol ?? ""}`}
          empty={NO_ACTIVITY}
        />
      )}
      <p className="sr-only" aria-live="polite">
        {live}
      </p>
    </Panel>
  );
}
