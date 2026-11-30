import { useEffect, useId, useState } from "react";
import { parseDecimal } from "../../lib/format";
import { MASK_BRL } from "../../lib/money";
import { useMoney } from "../../lib/privacy";

type DecimalFieldProps = {
  label: string;
  value: number;
  onChange: (value: number) => void;
  /** O que vem depois do campo ("% ao ano", "meses"). */
  suffix?: string;
  /** Reais por cota e afins: com o olho fechado, o campo mostra a máscara fora do foco. */
  money?: boolean;
  min?: number;
  max?: number;
  /** Casas decimais do texto mostrado (padrão 2). */
  digits?: number;
  hint?: string;
};

/** Tira os zeros do fim das casas decimais e o ponto que sobrar ("1.500" vira "1.5", "2.00" vira "2"). */
function trimDecimalZeros(text: string): string {
  let end = text.length;
  while (end > 0 && text[end - 1] === "0") end -= 1;
  if (text[end - 1] === ".") end -= 1;
  return text.slice(0, end);
}

/** O número como o campo o mostra: vírgula decimal, sem milhar ("0,0953"). */
function fieldText(value: number, digits: number): string {
  if (!Number.isFinite(value)) return "";
  const fixed = value.toFixed(digits);
  const trimmed = fixed.includes(".") ? trimDecimalZeros(fixed) : fixed;
  return trimmed.replace(".", ",");
}

/**
 * Um número digitado em pt-BR ("0,0953", "8,5"). O texto fica como a pessoa
 * escreveu até ela sair do campo ("0," não vira "0" no meio da digitação); um
 * valor fora de `min`/`max` ou que não é número é recusado com o motivo.
 */
export function DecimalField({ label, value, onChange, suffix, money: isMoney = false, min = 0, max, digits = 2, hint }: Readonly<DecimalFieldProps>) {
  const id = useId();
  const hintId = `${id}-hint`;
  const errorId = `${id}-error`;
  const money = useMoney();
  const [text, setText] = useState(() => fieldText(value, digits));
  const [focused, setFocused] = useState(false);
  const [error, setError] = useState<string | null>(null);

  // Um valor que muda de fora (o pré-preenchimento que chegou, a troca de ativo) reescreve o texto.
  useEffect(() => {
    setText((current) => {
      const shown = current.trim() === "" ? 0 : parseDecimal(current);
      return shown === value ? current : fieldText(value, digits);
    });
  }, [value, digits]);

  const change = (next: string) => {
    setText(next);
    const parsed = parseDecimal(next);
    if (next.trim() === "") {
      setError(null);
      onChange(0);
    } else if (parsed === null || parsed < min || (max !== undefined && parsed > max)) {
      setError(max === undefined ? `Use um número a partir de ${fieldText(min, digits)}.` : `Use um número de ${fieldText(min, digits)} a ${fieldText(max, digits)}.`);
    } else {
      setError(null);
      onChange(parsed);
    }
  };

  const masked = isMoney && money.hidden && !focused;
  return (
    <div className="field calc-field">
      <label htmlFor={id} className="field__label">
        {label}
      </label>
      <div className="calc-field__row">
        <input
          id={id}
          className="text-input"
          type="text"
          inputMode="decimal"
          autoComplete="off"
          value={masked ? MASK_BRL : text}
          aria-invalid={error !== null}
          aria-describedby={[hint ? hintId : null, error ? errorId : null].filter(Boolean).join(" ") || undefined}
          onFocus={() => setFocused(true)}
          onBlur={() => {
            setFocused(false);
            setText(fieldText(value, digits));
            setError(null);
          }}
          onChange={(event) => change(event.target.value)}
        />
        {suffix && <span className="calc-field__suffix">{suffix}</span>}
      </div>
      {hint && (
        <span id={hintId} className="field__hint">
          {hint}
        </span>
      )}
      {error && (
        <span id={errorId} className="form-error" role="alert">
          {error}
        </span>
      )}
    </div>
  );
}
