import { useId } from "react";
import { cx } from "../../lib/cx";
import { shortDay } from "./movementText";
import "./movement.css";

export type SessionOption = { session: string; label: string };

type SessionPickerProps = {
  /** Do mais velho ao mais novo. */
  options: readonly SessionOption[];
  value: string;
  onChange: (session: string) => void;
  today: string;
  className?: string;
};

const END_OF: Record<string, string> = { "‹": "Não há pregão anterior na lista", "›": "Não há pregão seguinte na lista" };

type StepProps = Readonly<{ symbol: string; to: string | undefined; today: string; onStep: (session: string) => void }>;

/** A seta diz para que pregão leva; na ponta da lista ela fica no lugar, sem ação, e o foco não se perde. */
function Step({ symbol, to, today, onStep }: StepProps) {
  const name = to === undefined ? END_OF[symbol] : `Ver o pregão de ${shortDay(to, today)}`;
  return (
    <button type="button" className="icon-btn session-picker__step" aria-label={name} title={name} aria-disabled={to === undefined || undefined} onClick={() => to && onStep(to)}>
      {symbol}
    </button>
  );
}

/** Escolhe o pregão: um a um pelas setas, ou qualquer dos 60 pela lista (do mais novo ao mais velho). */
export function SessionPicker({ options, value, onChange, today, className }: Readonly<SessionPickerProps>) {
  const id = useId();
  const at = options.findIndex((option) => option.session === value);
  return (
    <div className={cx("session-picker", className)}>
      <label className="session-picker__label" htmlFor={id}>
        Pregão
      </label>
      <div className="session-picker__row">
        <Step symbol="‹" to={options[at - 1]?.session} today={today} onStep={onChange} />
        <select id={id} className="session-picker__select" value={value} onChange={(event) => onChange(event.target.value)}>
          {options.toReversed().map((option) => (
            <option key={option.session} value={option.session}>
              {option.label}
            </option>
          ))}
        </select>
        <Step symbol="›" to={at < 0 ? undefined : options[at + 1]?.session} today={today} onStep={onChange} />
      </div>
    </div>
  );
}
