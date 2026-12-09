import { useId, useState } from "react";
import type { BasketSettings, CandidatesPage } from "../../api/basketTypes";
import type { StrategyClassShare } from "../../api/strategyTypes";
import type { AssetClass } from "../../api/types";
import { IconCheck } from "../../components/icons";
import { MoneyInput } from "../../components/MoneyInput";
import { cx } from "../../lib/cx";
import { plural } from "../../lib/format";
import { answeredOf } from "../market/criteriaStory";
import { BASKET_CLASSES, segmentProblem, sizeProblem } from "./basketStory";
import { pathClassName } from "./strategyStory";

/*
 * "A regra da cesta" (telas-f2-h § 1.2), no topo da página Cesta: as classes em
 * chips com a régua escrita e os três ajustes. Mesmo padrão do Prazo: trocar
 * refaz a cesta sem guardar ("só para ver"); guardar é um toque a mais, e
 * "Voltar à guardada" desfaz.
 */

/** "FIIs · 7 critérios": o chip diz a régua quando a classe já foi medida. */
function chipLabel(assetClass: AssetClass, page: CandidatesPage | undefined): string {
  const name = pathClassName(assetClass);
  if (!page) return name;
  const rules = Math.max(0, ...page.rows.map((r) => answeredOf(r).rules));
  return rules > 0 ? `${name} · ${rules} ${plural(rules, ["critério", "critérios"])}` : `${name} · sem pergunta ligada`;
}

type ChipsProps = {
  /** As classes da carteira (com meta ou valor), na ordem da Carteira. */
  classes: readonly AssetClass[];
  shares: readonly StrategyClassShare[];
  pages: ReadonlyMap<AssetClass, CandidatesPage>;
  onToggle: (assetClass: AssetClass) => void;
};

function ClassChips({ classes, shares, pages, onToggle }: Readonly<ChipsProps>) {
  const chosen = new Set(shares.map((s) => s.asset_class));
  return (
    <fieldset className="basket-rule__classes">
      <legend className="field__label">Classes</legend>
      <div className="basket-rule__chips">
        {classes.map((c) => {
          const measured = BASKET_CLASSES.includes(c);
          const on = chosen.has(c);
          if (!measured) {
            return (
              <span key={c} className="basket-rule__off">
                {pathClassName(c)} · sem régua
              </span>
            );
          }
          return (
            <button
              key={c}
              type="button"
              className={cx("chip", on && "is-active")}
              aria-pressed={on}
              // A cesta não fica sem classe: a última marcada não desmarca.
              disabled={on && chosen.size === 1}
              onClick={() => onToggle(c)}
            >
              {on && <IconCheck width={14} height={14} aria-hidden="true" />}
              {chipLabel(c, pages.get(c))}
            </button>
          );
        })}
      </div>
    </fieldset>
  );
}

type Texts = { size: string; segment: string };

type RuleProps = ChipsProps & {
  saved: BasketSettings;
  draft: BasketSettings | null;
  onDraft: (draft: BasketSettings | null) => void;
  onSave: (settings: BasketSettings) => void;
  saving: boolean;
};

/** O painel da regra: classes, liquidez mínima, tamanho e teto por segmento, com o estado escrito embaixo. */
export function BasketRule({ classes, shares, pages, onToggle, saved, draft, onDraft, onSave, saving }: Readonly<RuleProps>) {
  const ids = { liquidity: useId(), size: useId(), segment: useId(), status: useId() };
  const shown = draft ?? saved;
  const [texts, setTexts] = useState<Texts>({ size: String(shown.basket_size), segment: String(shown.max_per_segment) });
  const [touched, setTouched] = useState<{ size: boolean; segment: boolean }>({ size: false, segment: false });
  const errors = { size: touched.size ? sizeProblem(texts.size) : null, segment: touched.segment ? segmentProblem(texts.segment) : null };

  /** Muda um ajuste: valendo, refaz a cesta "só para ver"; igual ao guardado, volta ao guardado. */
  const change = (patch: Partial<BasketSettings>) => {
    const next = { ...shown, ...patch };
    const same = next.basket_size === saved.basket_size && next.min_liquidity === saved.min_liquidity && next.max_per_segment === saved.max_per_segment;
    onDraft(same ? null : next);
  };
  const reset = () => {
    setTexts({ size: String(saved.basket_size), segment: String(saved.max_per_segment) });
    setTouched({ size: false, segment: false });
    onDraft(null);
  };

  return (
    <div className="basket-rule">
      <ClassChips classes={classes} shares={shares} pages={pages} onToggle={onToggle} />
      <div className="basket-rule__fields">
        <div className="field">
          <label htmlFor={ids.liquidity} className="field__label">
            Liquidez mínima (por dia)
          </label>
          <MoneyInput id={ids.liquidity} value={shown.min_liquidity} onChange={(reais) => change({ min_liquidity: Math.max(0, reais) })} />
          <span className="field__hint">Média de 30 pregões. O limiar que as suas perguntas de FII e de ETF já usam é R$ 1 milhão.</span>
        </div>
        <div className="field">
          <label htmlFor={ids.size} className="field__label">
            Tamanho da cesta (por classe)
          </label>
          <input
            id={ids.size}
            className="text-input"
            inputMode="numeric"
            value={texts.size}
            aria-invalid={errors.size ? true : undefined}
            onChange={(event) => {
              const text = event.target.value;
              setTexts((t) => ({ ...t, size: text }));
              if (!sizeProblem(text)) change({ basket_size: Number(text) });
            }}
            onBlur={() => setTouched((t) => ({ ...t, size: true }))}
          />
          {errors.size ? (
            <span className="form-error" role="alert">
              {errors.size}
            </span>
          ) : (
            <span className="field__hint">De 3 a 10.</span>
          )}
        </div>
        <div className="field">
          <label htmlFor={ids.segment} className="field__label">
            Teto por segmento
          </label>
          <input
            id={ids.segment}
            className="text-input"
            inputMode="numeric"
            value={texts.segment}
            aria-invalid={errors.segment ? true : undefined}
            onChange={(event) => {
              const text = event.target.value;
              setTexts((t) => ({ ...t, segment: text }));
              if (!segmentProblem(text)) change({ max_per_segment: Number(text) });
            }}
            onBlur={() => setTouched((t) => ({ ...t, segment: true }))}
          />
          {errors.segment ? (
            <span className="form-error" role="alert">
              {errors.segment}
            </span>
          ) : (
            <span className="field__hint">FII: tipo e segmento; ação: subsetor. REIT sem tipo não tem teto por segmento.</span>
          )}
        </div>
      </div>
      <p id={ids.status} className="basket-rule__status" aria-live="polite">
        {draft === null ? (
          <span className="basket-rule__state">guardada</span>
        ) : (
          <>
            <span className="basket-rule__state">só para ver</span>
            <button type="button" className="link-btn" disabled={saving} onClick={() => onSave(draft)}>
              Guardar esta regra
            </button>
            <button type="button" className="link-btn" onClick={reset}>
              Voltar à guardada
            </button>
          </>
        )}
      </p>
      <p className="basket-rule__order">Ordem: aderência, cobertura, carteira antes, liquidez, ticker. Um papel por emissor; um ETF por índice.</p>
    </div>
  );
}
