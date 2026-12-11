import { useId } from "react";
import type { Indicator } from "../../api/marketTypes";
import { TermById } from "../../components/TermText";
import { criterionUnit, INDICATOR } from "./marketText";

export type RangeDraft = { min: string; max: string };

type RangeFieldProps = {
  indicator: Indicator;
  /** O critério leva a marca do termo (só o primeiro de cada termo no painel). */
  withTerm: boolean;
  draft: RangeDraft;
  includeMissing: boolean;
  onDraft: (draft: RangeDraft) => void;
  onIncludeMissing: (on: boolean) => void;
  /** A legenda, quando não é o nome por extenso do indicador ("Diferença para o Ibovespa (p.p.)"). */
  legend?: string;
  /** O nome dos campos para o leitor de tela, antes de "mínimo (%)"; padrão: o nome curto. */
  fieldName?: string;
  /** Uma linha de ajuda sob os campos (o que o zero quer dizer). */
  hint?: string;
};

/** Uma faixa: mínimo e máximo na unidade do indicador, e "incluir quem não tem o dado". */
export function RangeField({ indicator, withTerm, draft, includeMissing, onDraft, onIncludeMissing, legend, fieldName, hint }: Readonly<RangeFieldProps>) {
  const id = useId();
  const meta = INDICATOR[indicator];
  const unit = criterionUnit(indicator);
  const name = fieldName ?? meta.label;
  const hintId = hint ? `${id}-hint` : undefined;
  return (
    <fieldset className="market-range">
      <legend className="field__label">
        <TermById id={withTerm ? meta.term : undefined}>{legend ?? meta.long}</TermById>
      </legend>
      <div className="market-range__inputs">
        <input
          id={`${id}-min`}
          className="text-input market-range__input"
          inputMode="decimal"
          aria-label={`${name} mínimo (${unit})`}
          aria-describedby={hintId}
          placeholder="mín."
          value={draft.min}
          onChange={(event) => onDraft({ ...draft, min: event.target.value })}
        />
        <span className="market-range__to" aria-hidden="true">
          a
        </span>
        <input
          id={`${id}-max`}
          className="text-input market-range__input"
          inputMode="decimal"
          aria-label={`${name} máximo (${unit})`}
          aria-describedby={hintId}
          placeholder="máx."
          value={draft.max}
          onChange={(event) => onDraft({ ...draft, max: event.target.value })}
        />
        <span className="market-range__unit" aria-hidden="true">
          {unit}
        </span>
      </div>
      {indicator !== "price" && indicator !== "liquidity" && (
        <label className="market-range__missing">
          <input type="checkbox" checked={includeMissing} onChange={(event) => onIncludeMissing(event.target.checked)} />
          <span>Incluir quem não tem o dado</span>
        </label>
      )}
      {/* A ajuda por último: as caixas e as marcas das faixas lado a lado ficam alinhadas. */}
      {hint && (
        <p id={hintId} className="field__hint market-range__hint">
          {hint}
        </p>
      )}
    </fieldset>
  );
}
