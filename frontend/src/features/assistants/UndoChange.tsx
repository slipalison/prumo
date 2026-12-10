import type { Ref } from "react";
import type { AssistantChange } from "../../api/assistantsTypes";
import { cx } from "../../lib/cx";
import { addUndoConfirm, addUndoLabel, undoContext, type BlockedText } from "./changesStory";

/*
 * O Desfazer de uma mudança do assistente (mcp2 § 2.4.2): o botão (link em
 * Ajustes › Mudanças, botão neutro na faixa da Página do ativo) e, só na
 * entrada na carteira, a confirmação na própria linha, num `fieldset`. O
 * botão que confirma tem o tom de perigo do app, o mesmo do "Remover" da folha
 * do ativo: é a mesma consequência (o ativo sai da carteira) e aqui não há
 * Refazer.
 */

type UndoButtonProps = {
  change: AssistantChange;
  variant: "link" | "ghost";
  busy: boolean;
  onClick: () => void;
  buttonRef?: Ref<HTMLButtonElement>;
};

/** "Desfazer", com o ativo e a hora para o leitor de tela. */
export function UndoButton({ change, variant, busy, onClick, buttonRef }: Readonly<UndoButtonProps>) {
  const context = <span className="sr-only">{undoContext(change)}</span>;
  if (variant === "link") {
    return (
      <button ref={buttonRef} type="button" className="link-btn answer-history__action" disabled={busy} onClick={onClick}>
        Desfazer{context}
      </button>
    );
  }
  return (
    <button ref={buttonRef} type="button" className="btn btn--ghost batch-notice__action" disabled={busy} onClick={onClick}>
      <span className="btn__label">
        Desfazer{context}
      </span>
    </button>
  );
}

type UndoConfirmProps = {
  change: AssistantChange;
  busy: boolean;
  confirmRef: Ref<HTMLButtonElement>;
  onConfirm: () => void;
  onCancel: () => void;
  className?: string;
};

/** "Desfazer remove FORT3 da carteira Aposentadoria…" com Remover da carteira e Cancelar. */
export function UndoConfirm({ change, busy, confirmRef, onConfirm, onCancel, className }: Readonly<UndoConfirmProps>) {
  return (
    <fieldset className={cx("answer-clear__confirm", "change-confirm", "m-enter", className)} aria-label={addUndoLabel(change)}>
      <p>{addUndoConfirm(change)}</p>
      <div className="answer-clear__actions">
        <button
          ref={confirmRef}
          type="button"
          className={cx("btn", "btn--danger", "change-confirm__remove", busy && "is-loading")}
          disabled={busy}
          aria-busy={busy || undefined}
          onClick={onConfirm}
        >
          <span className="btn__label">Remover da carteira</span>
        </button>
        <button type="button" className="link-btn" disabled={busy} onClick={onCancel}>
          Cancelar
        </button>
      </div>
    </fieldset>
  );
}

/** "Não dá para desfazer: …" em texto atenuado (é proteção, não erro), com o link que resolve. */
export function BlockedLine({ blocked, className }: Readonly<{ blocked: BlockedText; className?: string }>) {
  return (
    <p className={className}>
      {blocked.text}
      {blocked.link && (
        <>
          {" "}
          <a className="link-btn change-blocked__link" href={blocked.link.href}>
            {blocked.link.label}
          </a>
        </>
      )}
    </p>
  );
}
