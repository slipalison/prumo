import { useId, useRef, useState } from "react";
import { useAnswerEvents } from "../../api/answers";
import type { AnswerEvent, AnswerEvents, AnswersTarget } from "../../api/answersTypes";
import { errorMessage } from "../../api/client";
import { SortBar } from "../../components/SortBar";
import { TermText } from "../../components/TermText";
import { cx } from "../../lib/cx";
import { effectiveOrder, orderKey } from "../../lib/sort";
import { useReorderGlide } from "../../lib/useReorderGlide";
import { useServerSort, useSort, withCount } from "../../lib/useSort";
import {
  answersCount,
  answerValueWord,
  batchActionLabel,
  dayTime,
  eventOriginLabel,
  eventPrompt,
  groupByBatch,
  historyCut,
  historyTitle,
  NO_HISTORY,
} from "./answersStory";
import { HISTORY_SORT } from "./historySort";

/*
 * "Mudanças nas suas respostas · N" (designer.md D2.10; design-engineer.md §
 * 6.4): aberto, agrupado por lote, da mais nova para a mais velha ou ao
 * contrário ("Ordenar por data", ordenado no servidor antes do teto de 200).
 * Cada lote diz quando, de onde e quantas, com o Desfazer (ou o Refazer de um
 * lote de desfeito) encostado à direita; cada mudança, "Pergunta": antes →
 * depois. O subtítulo diz o recorte que a ordem escolheu.
 */

type HistoryProps = {
  /** O ativo do histórico (a rota `…/answers/events`). */
  target: AnswersTarget;
  /** O histórico que veio com o questionário (do mais novo): é a lista no sentido padrão. */
  initial: AnswerEvents;
  /** Desfaz um lote inteiro (várias mudanças de uma vez). */
  onUndoBatch: (batchId: string) => void;
  /** Desfaz uma mudança só (o servidor recusa se ela já mudou de novo). */
  onUndoEvent: (eventId: string) => void;
  busy: boolean;
  /** O lote novo do assistente: o lampejo único no grupo dele. */
  flashBatch?: string | null;
  seen: Set<string>;
};

type BatchProps = Pick<HistoryProps, "onUndoBatch" | "onUndoEvent" | "busy" | "seen"> & { events: AnswerEvent[]; flash: boolean };

function Change({ event }: Readonly<{ event: AnswerEvent }>) {
  return (
    <li className={cx("answer-history__change", event.undone && "is-undone")}>
      {eventPrompt(event)}: {answerValueWord(event.before)} → <b>{answerValueWord(event.after)}</b>
    </li>
  );
}

function Batch({ events, onUndoBatch, onUndoEvent, busy, seen, flash }: Readonly<BatchProps>) {
  const [first] = events;
  if (!first) return null;
  const label = batchActionLabel(events);
  const allUndone = label === null;
  const act = () => {
    const open = events.filter((e) => !e.undone);
    const [only] = open;
    if (open.length === 1 && only) onUndoEvent(only.id);
    else onUndoBatch(first.batch_id);
  };
  return (
    <li data-key={first.batch_id} className={cx("answer-history__batch", allUndone && "is-undone", flash && "is-flash")}>
      <p className="answer-history__head">
        <span className="answer-history__when">{dayTime(first.at)}</span>
        <span className="auto-answer__tag">
          <TermText seen={seen}>{eventOriginLabel(first)}</TermText>
        </span>
        {first.scope === "portfolio" && <span className="answer-history__meta">na carteira</span>}
        {events.length > 1 && <span className="answer-history__meta">{answersCount(events.length)}</span>}
        {allUndone && <span className="answer-history__meta">desfeito</span>}
        {label && (
          <button type="button" className="link-btn answer-history__action" disabled={busy} onClick={act}>
            {label}
          </button>
        )}
      </p>
      <ul className="answer-history__changes">
        {events.map((event) => (
          <Change key={event.id} event={event} />
        ))}
      </ul>
    </li>
  );
}

/** O que o `useServerSort` lê quando a lista é a do questionário: já está na tela. */
const ARRIVED = { isSuccess: true, isError: false, isPlaceholderData: false } as const;

export function AnswerHistory({ target, initial, onUndoBatch, onUndoEvent, busy, flashBatch = null, seen }: Readonly<HistoryProps>) {
  const titleId = useId();
  const requested = useSort(HISTORY_SORT, { count: 0, server: true });
  const direction = effectiveOrder(HISTORY_SORT, requested.state)?.dir ?? "desc";
  // No sentido padrão a lista é a que veio com o questionário (já chegou); no outro, a da rota própria.
  const fromQuestionnaire = direction === "desc";
  const fetched = useAnswerEvents(target, direction, !fromQuestionnaire);
  useServerSort(requested, fromQuestionnaire ? ARRIVED : fetched);
  const current = fromQuestionnaire ? initial : fetched.data;
  // A ordem que falha não tira a lista: fica a última que esteve na tela.
  const [last, setLast] = useState(current);
  if (current && current !== last) setLast(current);
  const data = current ?? (requested.pending ? last : undefined);
  const total = data?.events_total ?? initial.events_total;
  const sort = withCount(requested, total);
  const shownDir = effectiveOrder(HISTORY_SORT, requested.displayed)?.dir ?? "desc";
  const cut = data ? historyCut(shownDir, data.events.length, data.events_total) : null;
  const groups = data ? groupByBatch(data.events) : [];
  const list = useRef<HTMLOListElement>(null);
  useReorderGlide(list, sort.enabled ? HISTORY_SORT.id : "", `${orderKey(requested.displayed)}#${groups.map((g) => g.batchId).join(",")}`);
  // O outro sentido a caminho: a lista de agora fica, um tom abaixo.
  const refreshing = requested.pending;
  return (
    <section className="answer-history" aria-labelledby={titleId}>
      <h3 id={titleId} className="answer-history__title">
        {historyTitle(total)}
      </h3>
      {cut && <p className="answer-history__cut">{cut}</p>}
      <SortBar sort={sort} />
      {fetched.isError && !requested.pending && !data && (
        <p className="form-error" role="alert">
          Não consegui ler o histórico agora. {errorMessage(fetched.error)}
        </p>
      )}
      {data?.events.length === 0 && <p className="answer-history__empty">{NO_HISTORY}</p>}
      {groups.length > 0 && (
        <ol ref={list} className={cx("answer-history__batches", refreshing && "is-refreshing")} aria-busy={refreshing || undefined}>
          {groups.map((group) => (
            <Batch
              key={group.batchId}
              events={group.events}
              onUndoBatch={onUndoBatch}
              onUndoEvent={onUndoEvent}
              busy={busy}
              seen={seen}
              flash={group.batchId === flashBatch}
            />
          ))}
        </ol>
      )}
    </section>
  );
}
