import { useId, useState } from "react";
import { formatMonth } from "../../lib/objectives";

/** O mês de hoje, `AAAA-MM`, no fuso de quem usa. */
function currentMonth(now: Date = new Date()): string {
  return `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, "0")}`;
}

type DeadlineFieldProps = {
  /** O prazo da conta na tela (o "só para ver" ou o guardado); `null` sem prazo. */
  value: string | null;
  /** O prazo guardado no objetivo. */
  saved: string | null;
  onChange: (month: string | null) => void;
  onSave: () => void;
  saving: boolean;
  /** Para o leitor de tela: de qual objetivo é o prazo. */
  objectiveName: string;
};

/**
 * O campo "Prazo" (telas-f1 § 1, o mesmo de Objetivos): trocar o mês refaz a
 * conta sem guardar; embaixo, o estado ("guardado" ou "só para ver", com
 * Guardar e Voltar). Mês de hoje ou passado não vai para a conta: a frase diz
 * qual mês vale.
 */
export function DeadlineField({ value, saved, onChange, onSave, saving, objectiveName }: Readonly<DeadlineFieldProps>) {
  const id = useId();
  const hintId = useId();
  const now = currentMonth();
  const [draft, setDraft] = useState(value ?? "");
  const [shown, setShown] = useState(value);
  // O prazo de fora mudou (outro objetivo, guardado): o campo acompanha.
  if (value !== shown) {
    setShown(value);
    setDraft(value ?? "");
  }
  const invalid = draft !== "" && draft <= now;

  const change = (next: string) => {
    setDraft(next);
    if (next === "") onChange(null);
    else if (next > now) onChange(next);
  };

  let status: React.ReactNode;
  if (invalid) {
    status = (
      <span className="deadline__error" role="alert">
        Escolha um mês depois de {formatMonth(now)}.
      </span>
    );
  } else if (value === null) {
    status = <span className="deadline__state">sem prazo</span>;
  } else if (value === saved) {
    status = <span className="deadline__state">guardado</span>;
  } else {
    status = (
      <span className="deadline__state">
        só para ver ·{" "}
        <button type="button" className="link-btn" onClick={onSave} disabled={saving} aria-label={`Guardar este prazo: ${objectiveName}`}>
          Guardar este prazo
        </button>
        {saved && (
          <>
            {" · "}
            <button type="button" className="link-btn" onClick={() => change(saved)}>
              Voltar a {formatMonth(saved)}
            </button>
          </>
        )}
      </span>
    );
  }

  return (
    <div className="deadline">
      <label htmlFor={id} className="deadline__label">
        Prazo
      </label>
      <input
        id={id}
        type="month"
        className="text-input deadline__input"
        value={draft}
        min={nextMonth(now)}
        aria-describedby={hintId}
        aria-invalid={invalid || undefined}
        onChange={(event) => change(event.target.value)}
      />
      <span id={hintId} className="deadline__status" aria-live="polite">
        {status}
      </span>
    </div>
  );
}

function nextMonth(month: string): string {
  const [y, m] = month.split("-").map(Number) as [number, number];
  return m === 12 ? `${y + 1}-01` : `${y}-${String(m + 1).padStart(2, "0")}`;
}
