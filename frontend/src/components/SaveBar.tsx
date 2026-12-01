import { saveBarStatus } from "../lib/saveBar";
import { MagneticButton } from "./MagneticButton";
import "../styles/saveBar.css";

type SaveBarProps = {
  /** Quantas coisas a pessoa mudou desde o que está salvo. */
  changes: number;
  /** Quantos campos estão com erro: o botão espera até serem corrigidos. */
  invalid: number;
  saving: boolean;
  /** O verbo e o objeto do botão ("Salvar regras"). */
  saveLabel: string;
  onSave: () => void;
  onDiscard: () => void;
};

/**
 * A barra de salvar de uma tela de formulário longo: presa embaixo da janela
 * (como o rodapé da folha do ativo), para o botão estar sempre ao alcance, com a
 * contagem do que mudou e o motivo quando o botão está apagado. É a ação
 * principal da tela; "Descartar mudanças" só aparece quando há o que descartar.
 */
export function SaveBar({ changes, invalid, saving, saveLabel, onSave, onDiscard }: Readonly<SaveBarProps>) {
  const status = saveBarStatus(changes, invalid);
  return (
    <div className="save-bar m-enter" role="group" aria-label="Salvar alterações" data-dirty={changes > 0 ? "" : undefined}>
      <p className="save-bar__status" role="status">
        <span key={status} className="save-bar__text">
          {status}
        </span>
      </p>
      <div className="save-bar__actions">
        {changes > 0 && (
          <button type="button" className="link-btn" onClick={onDiscard}>
            Descartar mudanças
          </button>
        )}
        <MagneticButton disabled={changes === 0 || invalid > 0} loading={saving} onClick={onSave}>
          {saveLabel}
        </MagneticButton>
      </div>
    </div>
  );
}
