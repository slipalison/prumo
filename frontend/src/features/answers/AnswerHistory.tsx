import { useId } from "react";
import type { AnswerEvent } from "../../api/answersTypes";
import { TermText } from "../../components/TermText";
import { cx } from "../../lib/cx";
import { answersCount, answerValueWord, batchActionLabel, dayTime, eventOriginLabel, eventPrompt, groupByBatch, historyTitle, NO_HISTORY } from "./answersStory";

/*
 * "Mudanças nas suas respostas · N" (designer.md D2.10; design-engineer.md §
 * 6.4): aberto, da mais nova para a mais velha, agrupado por lote. Cada lote
 * diz quando, de onde e quantas, com o Desfazer (ou o Refazer de um lote de
 * desfeito) encostado à direita; cada mudança, "Pergunta": antes → depois.
 */

type HistoryProps = {
  events: readonly AnswerEvent[];
  total: number;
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
    <li className={cx("answer-history__batch", allUndone && "is-undone", flash && "is-flash")}>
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

export function AnswerHistory({ events, total, onUndoBatch, onUndoEvent, busy, flashBatch = null, seen }: Readonly<HistoryProps>) {
  const titleId = useId();
  return (
    <section className="answer-history" aria-labelledby={titleId}>
      <h3 id={titleId} className="answer-history__title">
        {historyTitle(total)}
      </h3>
      {events.length === 0 && <p className="answer-history__empty">{NO_HISTORY}</p>}
      {events.length > 0 && (
        <ol className="answer-history__batches">
          {groupByBatch(events).map((group) => (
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
      {total > events.length && <p className="answer-history__more">As {events.length} mudanças mais novas, de {total}.</p>}
    </section>
  );
}
