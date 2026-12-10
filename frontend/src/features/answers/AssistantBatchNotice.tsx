import type { McpBatch } from "../../api/answersTypes";
import { IconHistory } from "../../components/icons";
import { TermText } from "../../components/TermText";
import { batchNotice, batchUndoneText, originLabel, undoCountLabel } from "./answersStory";

/*
 * O lote mais novo do assistente neste ativo, nos últimos 7 dias
 * (designer.md D2.9; design-engineer.md § 6.3): a única faixa tingida da seção,
 * porque é notícia. Desfeito, diz quantas voltaram e oferece o Refazer.
 */

type NoticeProps = {
  batch: McpBatch;
  symbol: string;
  onUndo: () => void;
  onRedo: (undoBatchId: string) => void;
  busy: boolean;
  /** Desfazer bloqueado, com o motivo à vista (a folha do ativo com resposta por salvar). */
  blockedReason?: string | null;
  seen: Set<string>;
};

export function AssistantBatchNotice({ batch, symbol, onUndo, onRedo, busy, blockedReason = null, seen }: Readonly<NoticeProps>) {
  const undoBatchId = batch.undo_batch_id;
  return (
    <div className="batch-notice">
      <IconHistory className="batch-notice__icon" width={18} height={18} aria-hidden="true" />
      {/* Só o texto é região viva: desfazer e refazer trocam a frase, e o leitor
          de tela ouve a frase nova sem repetir os botões. */}
      <output className="batch-notice__text">
        {batch.undone ? (
          batchUndoneText(batch)
        ) : (
          <>
            {batchNotice(batch, symbol)}{" "}
            <span className="auto-answer__tag">
              <TermText seen={seen}>{originLabel("mcp", batch.client_name)}</TermText>
            </span>
          </>
        )}
      </output>
      {batch.undone && undoBatchId && (
        <button type="button" className="link-btn batch-notice__action" disabled={busy} onClick={() => onRedo(undoBatchId)}>
          Refazer
        </button>
      )}
      {!batch.undone && (
        <button type="button" className="btn btn--ghost batch-notice__action" disabled={busy || blockedReason !== null} onClick={onUndo}>
          <span className="btn__label">{undoCountLabel(batch.count)}</span>
        </button>
      )}
      {!batch.undone && blockedReason && <p className="batch-notice__blocked">{blockedReason}</p>}
    </div>
  );
}
