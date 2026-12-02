import { useState } from "react";
import type { Asset } from "../../api/types";
import { TermText } from "../../components/TermText";
import { assetName } from "../../lib/rating";
import { useMoney } from "../../lib/privacy";
import { changeLine, noticeSince, scoreChangeLine, scoreChanges, SEEN_KEY } from "./autoAnswersStory";
import "../../styles/autoAnswers.css";

function readSeen(): Date | null {
  try {
    const raw = window.localStorage.getItem(SEEN_KEY);
    const date = raw ? new Date(raw) : null;
    return date && !Number.isNaN(date.getTime()) ? date : null;
  } catch {
    return null;
  }
}

function saveSeen(at: Date): void {
  try {
    window.localStorage.setItem(SEEN_KEY, at.toISOString());
  } catch {
    // Armazenamento bloqueado: o aviso volta ao recarregar.
  }
}

/**
 * Na Carteira: a nota de algum ativo mudou porque o dado mudou (uma resposta
 * automática que conta na nota foi de Sim para Não, de branco para Sim…), e a
 * nota muda o peso no aporte. "Entendi" esconde até a próxima mudança.
 */
export function AutoChangesNotice({ assets, now = new Date() }: Readonly<{ assets: readonly Asset[]; now?: Date }>) {
  const money = useMoney();
  const [seen, setSeen] = useState<Date | null>(readSeen);
  const changes = scoreChanges(assets, noticeSince(now, seen));
  if (changes.length === 0) return null;
  const marks = new Set<string>();
  return (
    <section className="auto-notice" aria-label="Notas que mudaram com o dado">
      <ul className="auto-notice__list">
        {changes.map((change) => (
          <li key={change.asset.id}>
            <strong>{scoreChangeLine(change, assetName(change.asset))}</strong>{" "}
            <TermText seen={marks}>{change.changes.map((c) => changeLine(c, money)).join(" ")}</TermText>
          </li>
        ))}
      </ul>
      <p className="auto-notice__foot">
        São respostas automáticas que contam na nota (perguntas que você deixou com o dado), e a nota muda o peso no aporte.
        <button
          type="button"
          className="link-btn"
          onClick={() => {
            saveSeen(now);
            setSeen(now);
          }}
        >
          Entendi
        </button>
      </p>
    </section>
  );
}
