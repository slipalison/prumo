import { useId } from "react";
import type { Facet } from "../../api/marketTypes";
import "./market.css";

type ListFieldProps = {
  label: string;
  options: readonly Facet[];
  chosen: readonly string[];
  onChange: (next: string[]) => void;
};

/** A escolha de setores (ou segmentos): uma lista para escolher e as escolhas como fichas que saem num toque. */
export function ListField({ label, options, chosen, onChange }: Readonly<ListFieldProps>) {
  const id = useId();
  const left = options.filter((o) => !chosen.includes(o.name));
  return (
    <div className="field market-list">
      <label htmlFor={id} className="field__label">
        {label}
      </label>
      <select
        id={id}
        className="text-input"
        value=""
        onChange={(event) => {
          if (event.target.value) onChange([...chosen, event.target.value]);
        }}
      >
        <option value="">{left.length === 0 ? "Todas as opções escolhidas" : "Escolha para filtrar"}</option>
        {left.map((option) => (
          <option key={option.name} value={option.name}>
            {option.name} ({option.count})
          </option>
        ))}
      </select>
      {chosen.length > 0 && (
        <ul className="market-list__chosen" aria-label={`${label}: escolhidos`}>
          {chosen.map((name) => (
            <li key={name}>
              <button type="button" className="chip is-active market-list__chip" onClick={() => onChange(chosen.filter((c) => c !== name))}>
                {name}
                <span className="sr-only"> (tirar do filtro)</span>
                <span aria-hidden="true"> ×</span>
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
