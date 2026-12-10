import type { ReactNode } from "react";
import type { AnswerMarket, AnswerQuestion } from "../../api/answersTypes";
import { AnswerToggle } from "../../components/AnswerToggle";
import { TermText } from "../../components/TermText";
import { cx } from "../../lib/cx";
import { useMoney } from "../../lib/privacy";
import { answerWord, evidenceDetail, evidenceHeadline } from "../autoAnswers/autoAnswersStory";
import { answerWhen, blankDataLine, ONLY_YOU_LINE, originLabel } from "./answersStory";
import type { RowState } from "./useAnswerFlow";

/*
 * Uma pergunta do questionário fora da carteira (designer.md D2.8;
 * design-engineer.md § 6.1): a pergunta, as pílulas e o rastro embaixo. O
 * rastro é feito de partes que nunca quebram no meio, com o "·" no fim de cada
 * uma (o CSS o põe), e o Desfazer encostado no fim.
 */

type RowProps = {
  question: AnswerQuestion;
  symbol: string;
  market: AnswerMarket;
  state: RowState | undefined;
  /** No filtro "Faltam", a pergunta respondida agora fica com o rastro "Respondida agora". */
  justAnswered: boolean;
  /** A linha é de um lote novo do assistente: o lampejo único (uma vez por sessão). */
  flash: boolean;
  /** As siglas que a seção já marcou ("MCP", "ROE"): a marca vai só na primeira vez. */
  seen: Set<string>;
  onAnswer: (value: boolean | null) => void;
  onUndo: (eventId: string, before: boolean | null) => void;
  onRedo: (batchId: string) => void;
  /** A resposta de antes da última mudança (o que o Desfazer da linha devolve). */
  before: boolean | null;
};

function Trace({ children, className }: Readonly<{ children: ReactNode; className?: string }>) {
  return <p className={cx("answer-trace", className)}>{children}</p>;
}

/** O rastro de quem tem resposta: "Sua resposta · via MCP · Claude · 09/12/2026 14:32 · Desfazer". */
function MineTrace({ question, justAnswered, seen, onUndo, before }: Readonly<Pick<RowProps, "question" | "justAnswered" | "seen" | "onUndo" | "before">>) {
  const mine = question.mine;
  if (!mine) return null;
  const when = answerWhen(mine.at, mine.origin);
  const eventId = question.last_event_id;
  return (
    <Trace>
      <span className="answer-trace__part">{justAnswered ? "Respondida agora" : "Sua resposta"}</span>
      <span className="answer-trace__part">
        <span className="auto-answer__tag answer-trace__origin">
          <TermText seen={seen}>{originLabel(mine.origin, mine.client_name)}</TermText>
        </span>
      </span>
      {when && <span className="answer-trace__part">{when}</span>}
      {eventId && (
        <button type="button" className="link-btn answer-trace__action" onClick={() => onUndo(eventId, before)}>
          Desfazer
        </button>
      )}
    </Trace>
  );
}

/** O que o dado diz quando a pessoa ainda não respondeu (ou quando não há dado). */
function DataTrace({ question, symbol, market, seen }: Readonly<Pick<RowProps, "question" | "symbol" | "market" | "seen">>) {
  const money = useMoney();
  const auto = question.auto;
  if (!auto) return <Trace className="answer-trace--prose">{ONLY_YOU_LINE}</Trace>;
  if (auto.answer === null) {
    return (
      <Trace className="answer-trace--prose answer-trace--blank">
        <TermText seen={seen}>{blankDataLine(auto.evidence, auto.reason, symbol, market)}</TermText>
      </Trace>
    );
  }
  return (
    <Trace className="answer-trace--prose">
      <TermText seen={seen}>{`Pelo dado: ${answerWord(auto.answer)} — ${evidenceDetail(auto.evidence, money)}`}</TermText>
    </Trace>
  );
}

/** A resposta da pessoa diz uma coisa e o dado outra: o dado e "Usar o dado" (limpa a dela). */
function Divergence({ question, seen, onAnswer }: Readonly<Pick<RowProps, "question" | "seen" | "onAnswer">>) {
  const money = useMoney();
  const auto = question.auto;
  const mine = question.mine;
  if (!auto || !mine) return null;
  if (auto.answer === null || mine.answer === auto.answer) return null;
  return (
    <p className="auto-answer__line auto-answer__line--diverges">
      <span>
        Pelo dado: <strong>{answerWord(auto.answer)}</strong> — <TermText seen={seen}>{evidenceHeadline(auto.evidence, money)}</TermText>
      </span>
      <button type="button" className="link-btn auto-answer__use" onClick={() => onAnswer(null)}>
        Usar o dado
      </button>
    </p>
  );
}

/** O rastro do momento: gravando, falhou ou desfeito; `null` quando vale o rastro da resposta. */
function StateTrace({ state, onRedo }: Readonly<{ state: RowState | undefined; onRedo: (batchId: string) => void }>) {
  if (state?.kind === "saving") {
    if (!state.slow) return null;
    return (
      <Trace className="answer-trace--saving">
        <span className="answer-trace__spinner" aria-hidden="true" />
        <span>Gravando…</span>
      </Trace>
    );
  }
  if (state?.kind === "failed") {
    return (
      <p className="answer-trace answer-trace--failed" role="alert">
        <span>{state.message}</span>
        <button type="button" className="link-btn link-btn--danger answer-trace__action" onClick={state.retry}>
          Tentar de novo
        </button>
      </p>
    );
  }
  if (state?.kind === "undone") {
    const batchId = state.batchId;
    return (
      <Trace>
        <span className="answer-trace__part">Desfeito</span>
        {batchId && (
          <button type="button" className="link-btn answer-trace__action" onClick={() => onRedo(batchId)}>
            Refazer
          </button>
        )}
      </Trace>
    );
  }
  return null;
}

/** A resposta que as pílulas mostram: a do toque (gravando), a da pessoa ou a do dado. */
function shownValue(question: AnswerQuestion, state: RowState | undefined): boolean | null {
  if (state?.kind === "saving") return state.value;
  return question.mine?.answer ?? question.auto?.answer ?? null;
}

export function AnswerRow({ question, symbol, market, state, justAnswered, flash, seen, onAnswer, onUndo, onRedo, before }: Readonly<RowProps>) {
  const value = shownValue(question, state);
  const saving = state?.kind === "saving";
  // A pílula tracejada é a do dado, sem resposta da pessoa (nem uma a caminho).
  const automatic = !saving && !question.mine && typeof question.auto?.answer === "boolean";
  // Gravando há menos de 300 ms, o rastro de antes fica (a pílula já mudou); depois, o do momento.
  const momentary = (saving && state.slow) || state?.kind === "failed" || state?.kind === "undone";
  const mine = momentary ? null : question.mine;
  return (
    <li className={cx("answer-row", flash && "is-flash")} data-question={question.question_id}>
      <AnswerToggle
        questionId={question.question_id}
        prompt={question.prompt}
        value={value}
        automatic={automatic}
        seen={seen}
        tag={automatic ? <span className="auto-answer__tag">Automática</span> : undefined}
        // Tocar na pílula marcada pelo dado confirma a mesma resposta à mão.
        onChange={(next) => onAnswer(automatic ? (next ?? value) : next)}
      >
        <StateTrace state={state} onRedo={onRedo} />
        {mine && <MineTrace question={question} justAnswered={justAnswered} seen={seen} onUndo={onUndo} before={before} />}
        {mine?.note && <p className="answer-trace answer-trace--prose answer-trace--note">Motivo dado pelo assistente: “{mine.note}”</p>}
        {!momentary && !question.mine && <DataTrace question={question} symbol={symbol} market={market} seen={seen} />}
        {mine && <Divergence question={question} seen={seen} onAnswer={onAnswer} />}
      </AnswerToggle>
    </li>
  );
}
