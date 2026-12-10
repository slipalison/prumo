import { useRef, useState } from "react";
import { useAssetChanges } from "../../api/assistants";
import type { AnswerMarket } from "../../api/answersTypes";
import type { AssistantChange } from "../../api/assistantsTypes";
import { IconHistory } from "../../components/icons";
import { Reveal } from "../../components/Reveal";
import { TermText } from "../../components/TermText";
import { cx } from "../../lib/cx";
import { useMoney } from "../../lib/privacy";
import { originLabel } from "../answers/answersStory";
import { blockedText, noticeRows, pageChangeDetail, pageChangeText, type NoticeRow } from "./changesStory";
import { BlockedLine, UndoButton, UndoConfirm } from "./UndoChange";
import { useChangeUndo, useUndoConfirm, type UndoOutcome } from "./useChangeUndo";
import "../answers/answers.css";
import "./changesNotice.css";

/*
 * A faixa "o que o assistente mudou aqui" na Página do ativo (mcp2 § 3.2):
 * a cara do aviso do lote de respostas (superfície tingida de informação, o
 * ícone uma vez, a frase dentro de `<output>`), com uma linha por mudança
 * recente que ainda vale. Informação, nunca alerta: o assistente fez o que a
 * pessoa permitiu. Sem nenhuma mudança, ou com o pedido falhando, a faixa não
 * existe (o assunto da página é o ativo; o registro fica em Ajustes).
 *
 * Quem a monta passa `key` com o símbolo: o retorno dos Desfazer desta visita
 * vale só para o ativo aberto.
 */

type RowProps = {
  row: NoticeRow;
  seen: Set<string>;
  busy: boolean;
  run: (change: AssistantChange, after?: () => void) => void;
};

function NoticeLine({ row, seen, busy, run }: Readonly<RowProps>) {
  const money = useMoney();
  const confirm = useUndoConfirm();
  const itemRef = useRef<HTMLLIElement>(null);
  const { change, result } = row;
  const open = result === null && change.can_undo;
  const detail = result === null ? pageChangeDetail(change, money) : null;
  const blocked = blockedText(change);
  const asks = change.action === "add_asset";
  const undo = () =>
    run(change, () => {
      confirm.close();
      itemRef.current?.focus();
    });
  return (
    <li ref={itemRef} tabIndex={-1} className={cx("changes-notice__item", result !== null && "is-done")}>
      {/* Só a frase é região viva: desfazer troca o texto, e o leitor de tela ouve a frase nova sem repetir os botões. */}
      <output className="batch-notice__text">
        {result ?? (
          <>
            {pageChangeText(change)}{" "}
            <span className="auto-answer__tag">
              <TermText seen={seen}>{originLabel("mcp", change.client_name)}</TermText>
            </span>
          </>
        )}
      </output>
      {open && !confirm.confirming && (
        <UndoButton change={change} variant="ghost" busy={busy} buttonRef={confirm.triggerRef} onClick={asks ? confirm.open : undo} />
      )}
      {detail && (
        <p className="changes-notice__detail">
          <TermText seen={seen}>{detail.text}</TermText>
          {detail.strong && (
            <b>
              <TermText seen={seen}>{detail.strong}</TermText>
            </b>
          )}
        </p>
      )}
      {result === null && blocked && <BlockedLine blocked={blocked} className="batch-notice__blocked" />}
      {/* Não deu: a frase do retorno já diz o porquê; fica só o caminho que resolve. */}
      {result !== null && blocked?.link && (
        <p className="batch-notice__blocked">
          <a className="link-btn change-blocked__link" href={blocked.link.href}>
            {blocked.link.label}
          </a>
        </p>
      )}
      {open && asks && confirm.confirming && (
        <UndoConfirm change={change} busy={busy} confirmRef={confirm.confirmRef} onConfirm={undo} onCancel={confirm.cancel} className="changes-notice__confirm" />
      )}
    </li>
  );
}

export function AssistantChangesNotice({ market, symbol }: Readonly<{ market: AnswerMarket; symbol: string }>) {
  const query = useAssetChanges(market, symbol);
  const [results, setResults] = useState<Record<string, UndoOutcome>>({});
  const { run, busy } = useChangeUndo((outcome) => setResults((current) => ({ ...current, [outcome.change.id]: outcome })));
  const [seen] = useState(() => new Set<string>());
  // "Recente" conta da abertura da página: uma linha não some sozinha enquanto a pessoa lê.
  const [openedAt] = useState(() => new Date());
  const rows = noticeRows(query.data ?? [], results, openedAt);
  if (rows.length === 0) return null;
  return (
    <Reveal className="batch-notice changes-notice">
      <IconHistory className="batch-notice__icon" width={18} height={18} aria-hidden="true" />
      <ul className="changes-notice__list" aria-label={`Mudanças do assistente em ${symbol}`}>
        {rows.map((row) => (
          <NoticeLine key={row.change.id} row={row} seen={seen} busy={busy} run={run} />
        ))}
      </ul>
    </Reveal>
  );
}
