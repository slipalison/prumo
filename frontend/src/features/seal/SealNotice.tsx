import { useState } from "react";
import type { Seal } from "../../api/sealTypes";
import { gradesLeft, noticeText, taskFromSeals } from "./sealGrades";
import { SEAL_GRADES_HREF } from "./sealLinks";
import "../../styles/autoAnswers.css";
import "./seal.css";

/** "Agora não" vale neste aparelho e não expira: quem não usa o selo não é cobrado de novo. */
const HIDDEN_KEY = "prumo.seal.notice-hidden";

function readHidden(): boolean {
  try {
    return window.localStorage.getItem(HIDDEN_KEY) === "1";
  } catch {
    return false;
  }
}

function saveHidden(): void {
  try {
    window.localStorage.setItem(HIDDEN_KEY, "1");
  } catch {
    // Armazenamento bloqueado: o aviso volta ao recarregar.
  }
}

/**
 * Na Carteira: que notas de segmento faltam para os ativos da pessoa, com o
 * caminho direto para elas. Só existe enquanto falta alguma.
 */
export function SealNotice({ seals }: Readonly<{ seals: Readonly<Record<string, Seal>> }>) {
  const [hidden, setHidden] = useState(readHidden);
  const task = taskFromSeals(seals);
  const left = gradesLeft(task);
  if (hidden || left === 0) return null;
  return (
    <section className="auto-notice seal-notice" aria-label="Notas de segmento que faltam">
      <p className="seal-notice__text">{noticeText(task)}</p>
      <p className="seal-notice__actions">
        <a className="link-btn" href={SEAL_GRADES_HREF}>
          {left === 1 ? "Dar a nota" : "Dar as notas"}
        </a>
        <button
          type="button"
          className="link-btn seal-notice__later"
          onClick={() => {
            saveHidden();
            setHidden(true);
          }}
        >
          Agora não
        </button>
      </p>
    </section>
  );
}
