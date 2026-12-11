import { useEffect, useState, type ReactNode } from "react";
import { useClearAnswers } from "../../api/answers";
import type { AnswerEvent, AnswerEvents, AnswersTarget, AssetAnswers, McpBatch } from "../../api/answersTypes";
import { errorMessage } from "../../api/client";
import { HowToRead } from "../../components/HowToRead";
import { IconAlert, IconInfo } from "../../components/icons";
import { Segmented } from "../../components/Segmented";
import { Term } from "../../components/Term";
import { useViewChoice } from "../../lib/viewChoice";
import { OutsideNotice, RulerTicks } from "../market/CriteriaParts";
import { CRITERIA_HOW, readingText } from "../market/criteriaStory";
import { AnswerHistory } from "./AnswerHistory";
import { AssistantBatchNotice } from "./AssistantBatchNotice";
import { AnswerRow } from "./AnswerRow";
import {
  ASSISTANT_LINE,
  autoFollowNotice,
  batchUndoneText,
  calculableParts,
  clearConfirmText,
  clearLinkText,
  filterLabels,
  insideAnswersText,
  isMissing,
  NOTHING_MISSING,
  readingOf,
  scoreParts,
  studyHeadline,
  studyNotice,
  undoneResultText,
  unfollowedText,
} from "./answersStory";
import { useAnswerFlow, type AnswerFlow } from "./useAnswerFlow";
import "./answers.css";

/*
 * O questionário respondível da seção "Seus critérios" (designer.md § 2;
 * design-engineer.md § 6): fora da carteira, todas as perguntas com Sim e Não
 * que gravam no toque, o rastro de cada resposta, o lote do assistente, o
 * histórico e o Limpar; na carteira, o resumo, o caminho para a aba Nota, o
 * lote do assistente e o histórico com Desfazer (a resposta em si se dá lá).
 */

const FILTERS = ["all", "missing"] as const;
type Filter = (typeof FILTERS)[number];

const FLASHED_KEY = "prumo.answers.flashed";

/** Os lotes do assistente que já piscaram nesta sessão (o lampejo é uma vez por lote). */
function flashedBatches(): string[] {
  try {
    const raw = window.sessionStorage.getItem(FLASHED_KEY);
    return raw ? (JSON.parse(raw) as string[]) : [];
  } catch {
    return [];
  }
}

/** O lote novo do assistente que ainda não piscou nesta sessão (decidido uma vez, ao montar). */
function useFreshBatch(batch: McpBatch | null): string | null {
  const [fresh] = useState(() => (batch && !batch.undone && !flashedBatches().includes(batch.batch_id) ? batch.batch_id : null));
  useEffect(() => {
    if (!fresh) return;
    try {
      window.sessionStorage.setItem(FLASHED_KEY, JSON.stringify([...flashedBatches(), fresh].slice(-50)));
    } catch {
      // Sem sessionStorage, pisca de novo na próxima visita: nada se perde.
    }
  }, [fresh]);
  return fresh;
}

/** A faixa de informação (o mesmo desenho do aviso fixo de quem está fora). */
function InfoNote({ children }: Readonly<{ children: ReactNode }>) {
  return (
    <div className="outside-notice">
      <IconInfo className="outside-notice__icon" width={16} height={16} aria-hidden="true" />
      <p className="outside-notice__text">{children}</p>
    </div>
  );
}

/** "nota até agora +6 · pode ir de −2 a +14 com as 8 que faltam · parte calculável: 7 sim · 1 não". */
function CountLine({ data }: Readonly<{ data: AssetAnswers }>) {
  const parts = scoreParts(data);
  const calc = data.calculable;
  const ticks = { yes: data.counts.yes, no: data.counts.no, no_data: 0, out_of_scale: 0 };
  if (parts.length === 0 && calc.rules === 0) return null;
  return (
    <div className="answer-count">
      <RulerTicks counts={ticks} />
      <p className="answer-count__line">
        {parts.map((part) => (
          <span key={part} className="answer-count__part">
            {part}
          </span>
        ))}
        {calc.rules > 0 && (
          <span className="answer-count__part">
            <Term id="parte-calculavel">parte calculável</Term>: {calculableParts(calc).join(" · ")}
          </span>
        )}
      </p>
    </div>
  );
}

/** O dado ainda em leitura, ou a SEC desligada: dito uma vez, acima das perguntas. */
function ReadingLine({ data }: Readonly<{ data: AssetAnswers }>) {
  const reading = readingOf(data.questions);
  const text = reading ? readingText(reading, data.market) : null;
  if (!text) return null;
  return (
    <p className="criteria-evidence__reading">
      <IconAlert width={14} height={14} aria-hidden="true" /> {text}
    </p>
  );
}

/** Seguir antes de responder, deixou de seguir, e o aviso fixo de quem está fora. */
function StudyNotices({ data }: Readonly<{ data: AssetAnswers }>) {
  const mine = data.counts.mine > 0;
  const calcAnswered = data.calculable.yes + data.calculable.no;
  return (
    <>
      {data.auto_follow_on_answer && !mine && <p className="answer-follow-note">{autoFollowNotice(data.symbol, data.market)}</p>}
      {data.auto_follow_on_answer && mine && <p className="answer-follow-note">{unfollowedText(data.symbol, data.market)}</p>}
      {mine ? <InfoNote>{studyNotice(data.symbol, data.market)}</InfoNote> : <OutsideNotice answered={calcAnswered} questions={data.counts.total} />}
    </>
  );
}

type BatchSlotProps = { data: AssetAnswers; flow: AnswerFlow; seen: Set<string>; blockedReason?: string | null };

/** O aviso do lote do assistente, com o Desfazer e o Refazer ligados ao fluxo. */
export function BatchSlot({ data, flow, seen, blockedReason = null }: Readonly<BatchSlotProps>) {
  const batch = data.latest_mcp_batch;
  if (!batch) return null;
  return (
    <AssistantBatchNotice
      batch={batch}
      symbol={data.symbol}
      busy={flow.busy}
      blockedReason={blockedReason}
      seen={seen}
      onUndo={() => flow.undoBatch(batch.batch_id, () => batchUndoneText(batch))}
      onRedo={(undoBatchId) => flow.undoBatch(undoBatchId, (result) => undoneResultText(result.undone, result.skipped))}
    />
  );
}

/** O histórico que veio com o questionário (do mais novo): o da rota própria parte dele. */
function historyOf(data: AssetAnswers): AnswerEvents {
  return { events: data.events, events_total: data.events_total };
}

/** A última mudança de cada pergunta, para o Desfazer da linha saber o que volta. */
function beforeOf(events: readonly AnswerEvent[], eventId: string | null): boolean | null {
  if (!eventId) return null;
  return events.find((e) => e.id === eventId)?.before ?? null;
}

type ClearProps = { data: AssetAnswers; target: AnswersTarget; onLive: (text: string) => void };

/** "Limpar todas as respostas de FORT3", com a confirmação na própria linha (nada apaga o histórico). */
function ClearAnswers({ data, target, onLive }: Readonly<ClearProps>) {
  const [confirming, setConfirming] = useState(false);
  const clear = useClearAnswers(target);
  if (data.counts.mine === 0) return null;
  if (!confirming) {
    return (
      <button type="button" className="link-btn answer-clear" onClick={() => setConfirming(true)}>
        {clearLinkText(data.symbol)}
      </button>
    );
  }
  return (
    <fieldset className="answer-clear__confirm" aria-label={clearLinkText(data.symbol)}>
      <p>{clearConfirmText(data.symbol, data.counts.mine)}</p>
      <div className="answer-clear__actions">
        <button
          type="button"
          className="btn btn--ghost"
          disabled={clear.isPending}
          onClick={() =>
            clear.mutate(undefined, {
              onSuccess: (result) => {
                setConfirming(false);
                onLive(`${result.cleared} ${result.cleared === 1 ? "resposta limpa" : "respostas limpas"}.`);
              },
            })
          }
        >
          <span className="btn__label">Limpar respostas</span>
        </button>
        <button type="button" className="link-btn" onClick={() => setConfirming(false)}>
          Cancelar
        </button>
      </div>
      {clear.isError && (
        <p className="form-error" role="alert">
          {errorMessage(clear.error)}
        </p>
      )}
    </fieldset>
  );
}

type StudyProps = { data: AssetAnswers; target: AnswersTarget; onAdd: () => void };

/** Fora da carteira: o questionário inteiro, respondível. */
export function StudyAnswers({ data, target, onAdd }: Readonly<StudyProps>) {
  const flow = useAnswerFlow(target);
  const [seen] = useState(() => new Set<string>());
  const [filter, setFilter] = useViewChoice<Filter>("ativo.questionario", FILTERS, "all");
  // No "Faltam", a pergunta respondida agora fica no lugar até trocar o filtro (a lista não pula debaixo do dedo).
  const [kept, setKept] = useState<ReadonlySet<string>>(() => new Set());
  const [extraLive, setExtraLive] = useState("");
  const fresh = useFreshBatch(data.latest_mcp_batch);
  const flashIds = new Set(data.events.filter((e) => e.batch_id === fresh).map((e) => e.question_id));
  const labels = filterLabels(data.counts);
  const shown = filter === "missing" ? data.questions.filter((q) => isMissing(q) || kept.has(q.question_id)) : data.questions;

  const chooseFilter = (next: Filter) => {
    setKept(new Set());
    setFilter(next);
  };
  const answer = (questionId: string, value: boolean | null) => {
    if (filter === "missing") setKept((current) => new Set(current).add(questionId));
    flow.answer(questionId, value);
  };

  return (
    <div className="study-answers">
      <h3 className="criteria-section__headline">{studyHeadline(data)}</h3>
      <CountLine data={data} />
      <StudyNotices data={data} />
      <BatchSlot data={data} flow={flow} seen={seen} />
      <ReadingLine data={data} />
      {data.counts.total > 0 && (
        <Segmented
          label="Quais perguntas mostrar"
          options={[
            { id: "all", label: labels.all },
            { id: "missing", label: labels.missing },
          ]}
          value={filter}
          onChange={chooseFilter}
        />
      )}
      {shown.length > 0 && (
        <ol className="answer-list" aria-label={`Perguntas do seu questionário para ${data.symbol}`}>
          {shown.map((question) => (
            <AnswerRow
              key={question.question_id}
              question={question}
              symbol={data.symbol}
              market={data.market}
              state={flow.rows[question.question_id]}
              justAnswered={filter === "missing" && kept.has(question.question_id)}
              flash={flashIds.has(question.question_id)}
              seen={seen}
              before={beforeOf(data.events, question.last_event_id)}
              onAnswer={(value) => answer(question.question_id, value)}
              onUndo={(eventId, before) => flow.undoRow(question.question_id, eventId, before)}
              onRedo={(batchId) => flow.redoRow(question.question_id, batchId)}
            />
          ))}
        </ol>
      )}
      {filter === "missing" && shown.length === 0 && <p className="answer-follow-note">{NOTHING_MISSING}</p>}
      <AnswerHistory
        target={target}
        initial={historyOf(data)}
        busy={flow.busy}
        seen={seen}
        onUndoBatch={(batchId) => flow.undoBatch(batchId, (result) => undoneResultText(result.undone, result.skipped))}
        onUndoEvent={flow.undoEvent}
      />
      <ClearAnswers data={data} target={target} onLive={setExtraLive} />
      <div className="criteria-section__actions">
        <button type="button" className="btn btn--primary" onClick={onAdd}>
          <span className="btn__label">Adicionar à carteira</span>
        </button>
        <p className="answer-assistant-line">
          {ASSISTANT_LINE}{" "}
          <a className="link-btn" href="#/ajustes/assistentes">
            Assistentes de IA
          </a>
        </p>
      </div>
      <HowToRead measures={CRITERIA_HOW.measures} scale={CRITERIA_HOW.scale} />
      <p className="sr-only" aria-live="polite">
        {extraLive || flow.live}
      </p>
    </div>
  );
}

type InsideProps = { data: AssetAnswers; target: AnswersTarget };

/** Na carteira: quantas respondidas, o caminho para a aba Nota, o lote do assistente e o histórico com Desfazer. */
export function PortfolioAnswers({ data, target }: Readonly<InsideProps>) {
  const flow = useAnswerFlow(target);
  const [seen] = useState(() => new Set<string>());
  const fresh = useFreshBatch(data.latest_mcp_batch);
  return (
    <div className="criteria-section__inside">
      <BatchSlot data={data} flow={flow} seen={seen} />
      <p>{insideAnswersText(data.counts)}</p>
      <a className="link-btn" href={`#/carteira?ativo=${encodeURIComponent(data.symbol)}&aba=nota`}>
        Abrir na aba Nota
      </a>
      <AnswerHistory
        target={target}
        initial={historyOf(data)}
        busy={flow.busy}
        seen={seen}
        flashBatch={fresh}
        onUndoBatch={(batchId) => flow.undoBatch(batchId, (result) => undoneResultText(result.undone, result.skipped))}
        onUndoEvent={flow.undoEvent}
      />
      <p className="sr-only" aria-live="polite">
        {flow.live}
      </p>
    </div>
  );
}
