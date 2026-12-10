import { useCallback, useEffect, useRef, useState } from "react";
import { useAnswerQuestion, useUndoAnswers } from "../../api/answers";
import type { AnswersTarget, AnswersUndone } from "../../api/answersTypes";
import { errorMessage } from "../../api/client";
import { useToast } from "../../components/toastContext";
import { followedNowText } from "./answersStory";

/*
 * O que acontece numa pergunta entre o toque e a resposta do servidor
 * (designer.md D2.2 e D2.9; design-engineer.md § 6.2): a pílula vai para a
 * escolha na hora (otimista), o rastro diz "Gravando…" só se passar de 300 ms,
 * a falha volta à resposta de antes com "Tentar de novo" na linha, e o
 * Desfazer da linha deixa "Desfeito · Refazer" até a pessoa responder de novo.
 * O leitor de tela ouve o resultado numa região viva da seção.
 */

/** Quanto esperar antes de mostrar "Gravando…" (abaixo disso a pílula já basta). */
const SLOW_MS = 300;

export type RowState =
  | { kind: "saving"; value: boolean | null; slow: boolean }
  | { kind: "failed"; message: string; retry: () => void }
  | { kind: "undone"; batchId: string | null };

export type AnswerFlow = {
  rows: Readonly<Record<string, RowState>>;
  /** O que a região viva da seção diz agora ("Salvo.", "Desfeito."). */
  live: string;
  answer: (questionId: string, value: boolean | null) => void;
  /** Desfaz a última mudança da pergunta; `before` é a resposta que volta (a pílula vai na hora). */
  undoRow: (questionId: string, eventId: string, before: boolean | null) => void;
  /** Desfaz o "Desfazer" da linha. */
  redoRow: (questionId: string, batchId: string) => void;
  /** Desfaz um lote inteiro (o do assistente, ou um do histórico). */
  undoBatch: (batchId: string, done: (result: AnswersUndone) => string) => void;
  /** Desfaz uma mudança do histórico pelo id dela. */
  undoEvent: (eventId: string) => void;
  busy: boolean;
};

export function useAnswerFlow(target: AnswersTarget): AnswerFlow {
  const write = useAnswerQuestion(target);
  const undo = useUndoAnswers();
  const toast = useToast();
  const [rows, setRows] = useState<Record<string, RowState>>({});
  const [live, setLive] = useState("");
  const timers = useRef(new Map<string, number>());
  useEffect(() => {
    const pending = timers.current;
    return () => {
      for (const timer of pending.values()) window.clearTimeout(timer);
    };
  }, []);

  const setRow = useCallback((questionId: string, state: RowState | null) => {
    setRows((current) => {
      const next = { ...current };
      if (state === null) delete next[questionId];
      else next[questionId] = state;
      return next;
    });
  }, []);

  /** Marca a linha como gravando e, passados 300 ms ainda gravando, mostra o anel. */
  const startSaving = useCallback(
    (questionId: string, value: boolean | null) => {
      window.clearTimeout(timers.current.get(questionId));
      setRow(questionId, { kind: "saving", value, slow: false });
      const timer = window.setTimeout(() => {
        setRows((current) => {
          const row = current[questionId];
          return row?.kind === "saving" ? { ...current, [questionId]: { ...row, slow: true } } : current;
        });
      }, SLOW_MS);
      timers.current.set(questionId, timer);
    },
    [setRow],
  );

  const stopTimer = (questionId: string) => {
    window.clearTimeout(timers.current.get(questionId));
    timers.current.delete(questionId);
  };

  const answer = (questionId: string, value: boolean | null) => {
    startSaving(questionId, value);
    write
      .mutateAsync({ questionId, answer: value })
      .then((result) => {
        setRow(questionId, null);
        setLive("Salvo.");
        if (result.followed_now) toast({ tone: "info", message: followedNowText(target.symbol, target.market) });
      })
      .catch((error: unknown) => {
        setRow(questionId, {
          kind: "failed",
          message: `Não consegui gravar a resposta agora. ${errorMessage(error)}`.trim(),
          retry: () => answer(questionId, value),
        });
      })
      .finally(() => stopTimer(questionId));
  };

  const undoRow = (questionId: string, eventId: string, before: boolean | null) => {
    startSaving(questionId, before);
    undo
      .mutateAsync({ event_id: eventId })
      .then((result) => {
        setRow(questionId, { kind: "undone", batchId: result.batch_id });
        setLive("Desfeito.");
      })
      .catch((error: unknown) => {
        setRow(questionId, { kind: "failed", message: errorMessage(error), retry: () => undoRow(questionId, eventId, before) });
      })
      .finally(() => stopTimer(questionId));
  };

  const redoRow = (questionId: string, batchId: string) => {
    setRow(questionId, null);
    undo.mutate(
      { batch_id: batchId },
      {
        onSuccess: () => setLive("Refeito."),
        onError: (error) => toast({ tone: "error", message: errorMessage(error) }),
      },
    );
  };

  const undoBatch = (batchId: string, done: (result: AnswersUndone) => string) => {
    undo.mutate(
      { batch_id: batchId },
      {
        onSuccess: (result) => {
          // Quem desfez pelo lote limpa o "Desfeito" das linhas: o lote fala por elas.
          setRows({});
          setLive(done(result));
        },
        onError: (error) => toast({ tone: "error", message: errorMessage(error) }),
      },
    );
  };

  const undoEvent = (eventId: string) => {
    undo.mutate(
      { event_id: eventId },
      {
        onSuccess: () => {
          setRows({});
          setLive("Desfeito.");
        },
        onError: (error) => toast({ tone: "error", message: errorMessage(error) }),
      },
    );
  };

  return { rows, live, answer, undoRow, redoRow, undoBatch, undoEvent, busy: undo.isPending };
}
