import { useId, type ReactNode } from "react";
import { formatMonth } from "../../lib/objectives";
import { deadlineError } from "./needStory";

type DeadlineFieldProps = {
  /** O prazo guardado no objetivo (`target_date`). */
  saved: string | null;
  /** O mês "só para ver"; `null` segue o guardado. */
  draft: string | null;
  onDraft: (month: string | null) => void;
  /** Guarda o mês "só para ver" no objetivo. */
  onSave: (month: string) => void;
  saving: boolean;
  /** O mês de hoje, `AAAA-MM`. */
  today: string;
  /** De qual objetivo é o prazo (leitor de tela). */
  objectiveName: string;
  /** Um erro que veio do servidor para o mês pedido (o 422 do prazo no passado). */
  error?: string | null;
};

type StatusProps = Omit<DeadlineFieldProps, "today" | "error"> & { fieldError: string | null };

/** O estado embaixo do campo: o erro, "só para ver" com Guardar e Voltar, "guardado" ou "sem prazo". */
function DeadlineStatus({ saved, draft, onDraft, onSave, saving, objectiveName, fieldError }: Readonly<StatusProps>): ReactNode {
  if (fieldError) {
    return (
      <span className="deadline-field__error" role="alert">
        {fieldError}
      </span>
    );
  }
  if (draft !== null && draft !== saved) {
    return (
      <>
        <span className="deadline-field__state">só para ver</span>
        <button type="button" className="link-btn" disabled={saving} onClick={() => onSave(draft)} aria-label={`Guardar este prazo: ${objectiveName}`}>
          Guardar este prazo
        </button>
        <button type="button" className="link-btn" onClick={() => onDraft(null)}>
          {saved ? `Voltar a ${formatMonth(saved)}` : "Voltar a sem prazo"}
        </button>
      </>
    );
  }
  return <span className="deadline-field__state">{saved ? "guardado" : "sem prazo"}</span>;
}

/**
 * O campo "Prazo" de Objetivos e de Estratégias (decisão do dono, telas-f1
 * § 1): trocar o mês refaz a conta sem guardar ("só para ver"); guardar é um
 * toque a mais, e "Voltar" desfaz. Embaixo, sempre o estado escrito:
 * "guardado", "só para ver" ou "sem prazo". Mês de hoje ou passado não vai
 * para a conta: a frase diz qual mês vale.
 */
export function DeadlineField(props: Readonly<DeadlineFieldProps>) {
  const { saved, draft, onDraft, today, error } = props;
  const id = useId();
  const statusId = useId();
  const fieldError = (draft === null ? null : deadlineError(draft, today)) ?? error ?? null;
  return (
    <div className="deadline-field">
      <label htmlFor={id} className="deadline-field__label">
        Prazo
      </label>
      <input
        id={id}
        type="month"
        className="text-input deadline-field__input"
        value={draft ?? saved ?? ""}
        aria-invalid={fieldError ? true : undefined}
        aria-describedby={statusId}
        onChange={(event) => onDraft(event.currentTarget.value === "" ? null : event.currentTarget.value)}
      />
      <span id={statusId} className="deadline-field__status" aria-live="polite">
        <DeadlineStatus {...props} fieldError={fieldError} />
      </span>
    </div>
  );
}
