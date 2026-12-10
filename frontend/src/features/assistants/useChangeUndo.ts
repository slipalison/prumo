import { useEffect, useRef, useState } from "react";
import { useUndoChange } from "../../api/assistants";
import type { AssistantChange } from "../../api/assistantsTypes";
import { errorMessage } from "../../api/client";
import { useToast } from "../../components/toastContext";
import { useMoney } from "../../lib/privacy";
import { undoResultText } from "./changesStory";

/** O retorno de um desfazer: a frase (para a região viva) e a mudança como ficou. */
export type UndoOutcome = { text: string; change: AssistantChange };

/**
 * O Desfazer de uma lista de mudanças (Ajustes › Mudanças ou a faixa da Página
 * do ativo): um pedido por vez, e enquanto ele corre todos os Desfazer da
 * lista ficam desligados. A falha de rede vira toast e a linha fica como
 * estava; o resto (desfeita, bloqueada depois, já desfeita) volta pelo
 * `onDone`, com a frase que o leitor de tela ouve.
 */
export function useChangeUndo(onDone: (outcome: UndoOutcome) => void) {
  const undo = useUndoChange();
  const toast = useToast();
  const money = useMoney();
  const run = (change: AssistantChange, after?: () => void) =>
    undo.mutate(change.id, {
      onSuccess: (result) => {
        onDone({ text: undoResultText(result, money), change: result.change });
        after?.();
      },
      onError: (error) => toast({ tone: "error", message: errorMessage(error) }),
    });
  return { run, busy: undo.isPending };
}

/**
 * A confirmação na própria linha (só a entrada na carteira pede): ao abrir, o
 * foco vai para o botão que confirma; ao cancelar, volta ao Desfazer que a
 * abriu.
 */
export function useUndoConfirm() {
  const [confirming, setConfirming] = useState(false);
  const triggerRef = useRef<HTMLButtonElement>(null);
  const confirmRef = useRef<HTMLButtonElement>(null);
  const backToTrigger = useRef(false);
  useEffect(() => {
    if (confirming) {
      confirmRef.current?.focus();
      return;
    }
    if (backToTrigger.current) {
      backToTrigger.current = false;
      triggerRef.current?.focus();
    }
  }, [confirming]);
  return {
    confirming,
    triggerRef,
    confirmRef,
    open: () => setConfirming(true),
    cancel: () => {
      backToTrigger.current = true;
      setConfirming(false);
    },
    close: () => setConfirming(false),
  };
}
