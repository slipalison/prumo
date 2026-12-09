import { useId, useState } from "react";
import type { StrategyClassShare } from "../../api/strategyTypes";
import type { AssetClass } from "../../api/types";
import { IconCheck } from "../../components/icons";
import { classColor } from "../../lib/assetClasses";
import { cx } from "../../lib/cx";
import { formatPercent, parseDecimal } from "../../lib/format";
import { defaultShares, pathClassName, sharesProblem } from "./strategyStory";

/** Uma classe que pode entrar num direcionado: a fatia de hoje e a meta, escritas no chip. */
export type ShareClass = { asset_class: AssetClass; percent: number; target_percent: number };

type ClassShareChipsProps = {
  /** O nome do grupo ("Para quais classes?"). */
  legend: string;
  classes: readonly ShareClass[];
  shares: readonly StrategyClassShare[];
  onChange: (shares: StrategyClassShare[]) => void;
  /** No quadro pede duas classes ou mais; no Aportar, uma basta. */
  context: "board" | "aportar";
  /** O `id` da frase do problema, para o botão que ela desliga apontar para ela (`aria-describedby`). */
  problemId?: string;
  /**
   * Objetivo de renda: as classes que não pagam proventos (Renda Fixa sem
   * renda por cota, cripto). O chip diz "não paga proventos" antes de a pessoa
   * escolher (I13 da revisão do designer); a escolha continua livre.
   */
  notPaying?: readonly AssetClass[];
};

/**
 * Os chips das classes de um direcionado (telas-f1 §§ 2.1 e 3.1): cada chip
 * diz a fatia de hoje e a meta; marcado, ganha um campo de %, com a divisão
 * padrão pela proporção das metas. A validação fica em linha, embaixo, à vista.
 */
export function ClassShareChips({ legend, classes, shares, onChange, context, problemId: givenId, notPaying = [] }: Readonly<ClassShareChipsProps>) {
  const ownId = useId();
  const problemId = givenId ?? ownId;
  const chosen = new Set(shares.map((s) => s.asset_class));
  const problem = sharesProblem(shares, context);
  const showShares = shares.length > 1;

  const toggle = (assetClass: AssetClass) => {
    const next = chosen.has(assetClass) ? shares.map((s) => s.asset_class).filter((c) => c !== assetClass) : [...shares.map((s) => s.asset_class), assetClass];
    // A ordem da Carteira, não a do clique: o nome do caminho sai sempre igual.
    const ordered = classes.filter((c) => next.includes(c.asset_class));
    onChange(defaultShares(ordered));
  };

  const setShare = (assetClass: AssetClass, value: number) => {
    onChange(shares.map((s) => (s.asset_class === assetClass ? { ...s, share: value } : s)));
  };

  return (
    <fieldset className="share-chips" aria-describedby={problem ? problemId : undefined}>
      <legend className="share-chips__legend">{legend}</legend>
      <div className="share-chips__list">
        {classes.map((c) => {
          const on = chosen.has(c.asset_class);
          const share = shares.find((s) => s.asset_class === c.asset_class);
          const name = pathClassName(c.asset_class);
          return (
            <div key={c.asset_class} className={cx("share-chip", on && "is-on")}>
              <button
                type="button"
                className={cx("chip share-chip__toggle", on && "is-active")}
                style={{ ["--chip-color" as string]: classColor(c.asset_class) }}
                aria-pressed={on}
                onClick={() => toggle(c.asset_class)}
              >
                {on ? <IconCheck width={14} height={14} aria-hidden="true" /> : <span className="chip__dot" aria-hidden="true" />}
                <span className="share-chip__name">{name}</span>
                <span className="share-chip__figures">
                  {formatPercent(c.percent)} · meta {formatPercent(c.target_percent)}
                  {notPaying.includes(c.asset_class) && <span className="share-chip__unpaid"> · não paga proventos</span>}
                </span>
              </button>
              {on && showShares && share && (
                <ShareInput name={name} value={share.share} invalid={problem !== null} onChange={(value) => setShare(c.asset_class, value)} />
              )}
            </div>
          );
        })}
      </div>
      {problem && (
        <output id={problemId} className={cx("share-chips__problem", shares.length === 0 && "is-hint")}>
          {problem}
        </output>
      )}
    </fieldset>
  );
}

const shareText = (value: number) => String(value).replace(".", ",");

/** O campo de % de uma classe: guarda o que se digita ("33,") e entrega o número com até duas casas. */
function ShareInput({ name, value, invalid, onChange }: Readonly<{ name: string; value: number; invalid: boolean; onChange: (value: number) => void }>) {
  const [text, setText] = useState(shareText(value));
  const [seen, setSeen] = useState(value);
  // A divisão mudou por fora (classe marcada ou tirada): o campo mostra a nova.
  if (value !== seen) {
    setSeen(value);
    if ((parseDecimal(text) ?? 0) !== value) setText(shareText(value));
  }
  return (
    <label className="share-chip__share">
      <span className="sr-only">Parte de {name}, em %</span>
      <input
        className="text-input share-chip__input"
        inputMode="decimal"
        value={text}
        aria-invalid={invalid || undefined}
        onChange={(event) => {
          setText(event.target.value);
          const parsed = parseDecimal(event.target.value);
          const next = parsed === null ? 0 : Math.round(parsed * 100) / 100;
          setSeen(next);
          onChange(next);
        }}
      />
      <span aria-hidden="true">%</span>
    </label>
  );
}
