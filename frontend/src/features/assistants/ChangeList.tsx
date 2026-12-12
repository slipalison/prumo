import { useRef } from "react";
import type { AssistantChange } from "../../api/assistantsTypes";
import { TermText } from "../../components/TermText";
import { cx } from "../../lib/cx";
import { useMoney } from "../../lib/privacy";
import { orderKey } from "../../lib/sort";
import { useReorderGlide } from "../../lib/useReorderGlide";
import type { SortControl } from "../../lib/useSort";
import { dayTime, originLabel } from "../answers/answersStory";
import { blockedText, changeHref, changeLine, changeSubject, undoneText } from "./changesStory";
import { BlockedLine, UndoButton, UndoConfirm } from "./UndoChange";
import { useChangeUndo, useUndoConfirm } from "./useChangeUndo";

/*
 * Ajustes › Assistentes de IA › Atividade › Mudanças (mcp2 § 2.4.1): cada
 * mudança na forma do lote de respostas da visão ao lado — cabeçalho com
 * quando, quem e qual ativo (ou carteira), e embaixo a frase com ele como sujeito. Uma
 * forma só nas duas visões. Bloqueada é texto atenuado, sem ícone nem cor de
 * erro: é a proteção de não apagar o que mudou depois.
 */

type RowProps = {
  change: AssistantChange;
  seen: Set<string>;
  busy: boolean;
  run: (change: AssistantChange, after?: () => void) => void;
};

function ChangeRow({ change, seen, busy, run }: Readonly<RowProps>) {
  const money = useMoney();
  const confirm = useUndoConfirm();
  const rowRef = useRef<HTMLLIElement>(null);
  const line = changeLine(change, money);
  const blocked = blockedText(change);
  const href = changeHref(change);
  const asks = change.action === "add_asset";
  // Desfeita, o botão some: o foco fica na linha (o retorno é anunciado pelo painel).
  const undo = () =>
    run(change, () => {
      confirm.close();
      rowRef.current?.focus();
    });
  return (
    <li ref={rowRef} tabIndex={-1} data-key={change.id} className={cx("answer-history__batch", "mcp-change", change.undone && "is-undone")}>
      <p className="answer-history__head">
        <span className="answer-history__when">{dayTime(change.at)}</span>
        <span className="auto-answer__tag">
          <TermText seen={seen}>{originLabel("mcp", change.client_name)}</TermText>
        </span>
        {href === null ? (
          <span className="mcp-activity__asset">{changeSubject(change)}</span>
        ) : (
          <a className="link-btn mcp-activity__asset" href={href}>
            {changeSubject(change)}
          </a>
        )}
        {change.undone && <span className="answer-history__meta mcp-change__undone">{undoneText(change.undone)}</span>}
        {change.can_undo && !confirm.confirming && (
          <UndoButton change={change} variant="link" busy={busy} buttonRef={confirm.triggerRef} onClick={asks ? confirm.open : undo} />
        )}
      </p>
      {/* Um só filho: a lista do lote é uma grade, e a frase com o termo não pode virar itens soltos. */}
      <p className="answer-history__changes">
        <span>
          <TermText seen={seen}>{line.text}</TermText>
          {line.strong && (
            <b>
              <TermText seen={seen}>{line.strong}</TermText>
            </b>
          )}
        </span>
      </p>
      {blocked && <BlockedLine blocked={blocked} className="mcp-change__blocked" />}
      {asks && change.can_undo && confirm.confirming && (
        <UndoConfirm change={change} busy={busy} confirmRef={confirm.confirmRef} onConfirm={undo} onCancel={confirm.cancel} className="mcp-change__confirm" />
      )}
    </li>
  );
}

type ChangeListProps = {
  /** Na ordem que o servidor mandou (a ordem escolhida, antes do teto de 100). */
  changes: readonly AssistantChange[];
  sort: SortControl<AssistantChange>;
  /** A lista nova ainda não chegou: a de agora fica, um tom abaixo. */
  busy: boolean;
  seen: Set<string>;
  /** A frase do retorno, para a região viva do painel. */
  onResult: (text: string) => void;
};

export function ChangeList({ changes, sort, busy: refreshing, seen, onResult }: Readonly<ChangeListProps>) {
  const { run, busy } = useChangeUndo((outcome) => onResult(outcome.text));
  const list = useRef<HTMLOListElement>(null);
  useReorderGlide(list, sort.enabled ? sort.spec.id : "", `${orderKey(sort.displayed)}#${changes.map((change) => change.id).join(",")}`);
  return (
    <ol
      ref={list}
      className="answer-history__batches mcp-activity__batches sort-list"
      aria-label="Mudanças dos assistentes"
      aria-busy={refreshing || undefined}
    >
      {changes.map((change) => (
        <ChangeRow key={change.id} change={change} seen={seen} busy={busy} run={run} />
      ))}
    </ol>
  );
}
