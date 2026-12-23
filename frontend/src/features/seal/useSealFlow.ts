import { useQueryClient } from "@tanstack/react-query";
import { useCallback, useEffect, useRef, useState } from "react";
import { ApiError, errorMessage } from "../../api/client";
import { refreshSeals, useSealSave } from "../../api/sealQueries";
import type { SealPatch } from "../../api/sealTypes";

/*
 * O que acontece entre o toque numa nota (ou a saída de um campo de limite) e a
 * resposta do servidor (docs/design.md, "Selo Prumo"): o controle muda na hora,
 * a linha diz "Gravando…" só se passar de 300 ms, depois "Gravado · antes: X ·
 * Desfazer"; na falha o controle volta e a linha oferece tentar de novo. O
 * leitor de tela ouve o resultado uma vez, na região viva da tela.
 */

/** Abaixo disso o controle no lugar novo já basta. */
const SLOW_MS = 300;

export type SealLine =
  | { kind: "saving"; slow: boolean }
  | { kind: "saved"; before: string; undo: () => void }
  | { kind: "undone" }
  /** `retry: null`: o servidor recusou o valor (422), e repetir o pedido não muda a resposta. */
  | { kind: "failed"; message: string; retry: (() => void) | null };

export type SealChange = {
  /** A linha onde o resultado aparece. */
  row: string;
  patch: SealPatch;
  undo: SealPatch;
  /** O valor de antes, como a linha o escreve. */
  before: string;
  /** O que continua valendo se a gravação falhar, em uma frase ("Continua valendo a calculada (Estável)."). */
  kept?: string;
  /** O que o leitor de tela ouve depois de os selos se refazerem. */
  announce: (undone: boolean) => string;
};

export type SealFlow = {
  lines: Readonly<Record<string, SealLine>>;
  /** O que a região viva diz; `turn` troca o nó, e o mesmo texto volta a ser lido. */
  live: { turn: number; text: string };
  save: (change: SealChange) => void;
};

/** A recusa do servidor pelo valor: a mensagem é dele, e tentar de novo não adianta. */
const refused = (error: unknown) => error instanceof ApiError && error.status === 422;

export function useSealFlow(): SealFlow {
  const client = useQueryClient();
  const { mutateAsync } = useSealSave();
  const [lines, setLines] = useState<Record<string, SealLine>>({});
  const [live, setLive] = useState({ turn: 0, text: "" });
  const turns = useRef(new Map<string, number>());
  const timers = useRef(new Set<number>());

  useEffect(() => {
    const pending = timers.current;
    return () => {
      for (const timer of pending) window.clearTimeout(timer);
    };
  }, []);

  const send = useCallback(
    async (change: SealChange, undoing: boolean): Promise<void> => {
      const turn = (turns.current.get(change.row) ?? 0) + 1;
      turns.current.set(change.row, turn);
      // O resultado de um toque antigo não escreve por cima do mais novo da mesma linha.
      const setLine = (line: SealLine) => {
        if (turns.current.get(change.row) === turn) setLines((current) => ({ ...current, [change.row]: line }));
      };
      setLine({ kind: "saving", slow: false });
      const timer = window.setTimeout(() => setLine({ kind: "saving", slow: true }), SLOW_MS);
      timers.current.add(timer);
      let said = "";
      try {
        await mutateAsync(undoing ? change.undo : change.patch);
        setLine(undoing ? { kind: "undone" } : { kind: "saved", before: change.before, undo: () => void send(change, true) });
      } catch (error) {
        const again = refused(error) ? null : () => void send(change, undoing);
        // Na falha do Desfazer, o que continua valendo é a nota nova: a frase de antes não serve.
        const kept = undoing ? "" : (change.kept ?? "");
        const message = again ? ["Não deu para gravar.", kept].filter(Boolean).join(" ") : errorMessage(error);
        said = message;
        setLine({ kind: "failed", message, retry: again });
      } finally {
        window.clearTimeout(timer);
        timers.current.delete(timer);
      }
      const last = await refreshSeals(client);
      if (last) setLive((current) => ({ turn: current.turn + 1, text: said || change.announce(undoing) }));
    },
    [client, mutateAsync],
  );

  const save = useCallback((change: SealChange) => void send(change, false), [send]);
  return { lines, live, save };
}
