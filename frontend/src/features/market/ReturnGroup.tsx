import { useEffect, useId, useRef, useState } from "react";
import type { ReturnIndicator, ReturnWindow, Universe } from "../../api/marketTypes";
import { IconCheck } from "../../components/icons";
import { Segmented } from "../../components/Segmented";
import { Term } from "../../components/Term";
import { TermText } from "../../components/TermText";
import { ViewSwapProvider } from "../../components/viewSwap";
import { cx } from "../../lib/cx";
import { SymbolCombobox } from "../portfolio/SymbolCombobox";
import type { Choice } from "./criteria";
import { INDICATOR, RETURN_INDICATORS } from "./marketText";
import { RangeField, type RangeDraft } from "./RangeField";
import {
  backToDefaultLabel,
  chipLabel,
  contraRangeHint,
  contraRangeName,
  FIXED_REFERENCES,
  isDefaultOnly,
  isFixedReference,
  LIMIT_NOTICE,
  MAX_REFERENCES,
  PERIOD_LABEL,
  PERIODS,
  REFERENCES_HELP,
  windowDates,
} from "./returnsText";
import type { ReturnLens } from "./useReturnLens";

const EMPTY_DRAFT: RangeDraft = { min: "", max: "" };
const PERIOD_OPTIONS = PERIODS.map((period) => ({ id: period, label: PERIOD_LABEL[period] }));

type ReturnGroupProps = {
  universe: Universe;
  control: ReturnLens;
  /** A janela da tabela na tela (muda só quando a tabela nova chega). */
  window: ReturnWindow | null | undefined;
  choice: Choice;
  onDraft: (indicator: ReturnIndicator, draft: RangeDraft) => void;
  onIncludeMissing: (indicator: ReturnIndicator, on: boolean) => void;
};

/** O nome da faixa: as duas primeiras pelo indicador; a Contra, pela referência escolhida. */
function rangeNames(indicator: ReturnIndicator, refs: readonly string[]): { legend?: string; fieldName: string; hint?: string } {
  if (indicator !== "excess_return") return { fieldName: INDICATOR[indicator].long };
  const name = contraRangeName(refs);
  return { legend: `${name} (p.p.)`, fieldName: name, hint: contraRangeHint(refs) };
}

/**
 * O grupo "Retorno no período", no topo de Seus critérios: o período, as
 * referências da comparação e as três faixas, juntos (a faixa Contra só tem
 * sentido junto da referência). Período e fichas vão ao servidor na hora; a
 * janela de datas troca quando a tabela nova chega e, até lá, fica um tom
 * abaixo como ela.
 */
export function ReturnGroup({ universe, control, window, choice, onDraft, onIncludeMissing }: Readonly<ReturnGroupProps>) {
  const ids = { window: useId(), search: useId(), help: useId() };
  const [text, setText] = useState("");
  const chips = useRef(new Map<string, HTMLButtonElement>());
  // Depois de tirar um papel, o foco vai para a ficha seguinte ou, sem ela, para a busca.
  const focusAfter = useRef<string | null>(null);
  const { lens } = control;
  const full = lens.refs.length >= MAX_REFERENCES;
  const tickers = lens.refs.filter((code) => !isFixedReference(code));
  const dates = windowDates(window);
  useEffect(() => {
    const target = focusAfter.current;
    if (target === null) return;
    focusAfter.current = null;
    const chip = chips.current.get(target);
    if (chip) chip.focus();
    else document.getElementById(ids.search)?.focus();
  });
  const removeTicker = (code: string) => {
    const next = tickers[tickers.indexOf(code) + 1];
    if (control.remove(code)) focusAfter.current = next ?? "";
  };
  const bindChip = (code: string) => (element: HTMLButtonElement | null) => {
    if (element) chips.current.set(code, element);
    else chips.current.delete(code);
  };
  const notice = control.notice ?? (full ? LIMIT_NOTICE : null);

  return (
    <fieldset className="market-returns">
      <legend className="market-returns__title">Retorno no período</legend>
      <div className="market-returns__period">
        {/* O nome à vista; o do leitor de tela é o do grupo ("Período do retorno"). */}
        <span className="field__label" aria-hidden="true">
          Período
        </span>
        {/* O período é lente, não visão: o corpo do painel não reentra quando ele muda. */}
        <ViewSwapProvider value={null}>
          <Segmented label="Período do retorno" options={PERIOD_OPTIONS} value={lens.period} onChange={control.setPeriod} describedBy={dates ? ids.window : undefined} />
        </ViewSwapProvider>
        {dates && (
          <p id={ids.window} className={cx("market-returns__window", control.pending && "is-refreshing")}>
            de {dates.from} (a <Term id="data-base">data-base</Term>) a {dates.to}
          </p>
        )}
      </div>
      <fieldset className="market-returns__refs">
        <legend className="field__label">Comparar com</legend>
        <div className="chips market-returns__chips">
          {FIXED_REFERENCES.map(({ code }) => {
            const on = lens.refs.includes(code);
            return (
              <button
                key={code}
                ref={bindChip(code)}
                type="button"
                className={cx("chip market-returns__chip", on && "is-active")}
                aria-pressed={on}
                disabled={full && !on}
                onClick={() => control.toggle(code)}
              >
                {on && <IconCheck className="market-returns__check" width={14} height={14} aria-hidden="true" />}
                {chipLabel(universe, code)}
              </button>
            );
          })}
          {tickers.map((code) => (
            <button key={code} ref={bindChip(code)} type="button" className="chip is-active market-returns__chip" onClick={() => removeTicker(code)}>
              {code}
              <span aria-hidden="true"> ×</span>
              <span className="sr-only"> (tirar da comparação)</span>
            </button>
          ))}
        </div>
      </fieldset>
      <div className="market-returns__search">
        <SymbolCombobox
          id={ids.search}
          label="Outro ativo da B3"
          placeholder="ITUB4, KNRI11…"
          value={text}
          onChange={setText}
          onSelect={(suggestion) => {
            setText("");
            control.add(suggestion);
          }}
          disabled={full}
          describedBy={ids.help}
        />
        {!isDefaultOnly(universe, lens.refs) && (
          <button type="button" className="link-btn market-returns__back" onClick={control.backToDefault}>
            {backToDefaultLabel(universe)}
          </button>
        )}
      </div>
      <div className="market-returns__notes">
        <output className="field__hint market-returns__notice">{notice}</output>
        <p id={ids.help} className="field__hint market-returns__help">
          <TermText>{REFERENCES_HELP}</TermText>
        </p>
      </div>
      <div className="market-returns__ranges">
        {RETURN_INDICATORS.map((indicator) => (
          <RangeField
            key={`${universe}-${indicator}`}
            indicator={indicator}
            withTerm
            draft={choice.drafts[indicator] ?? EMPTY_DRAFT}
            includeMissing={choice.includeMissing.includes(indicator)}
            onDraft={(draft) => onDraft(indicator, draft)}
            onIncludeMissing={(on) => onIncludeMissing(indicator, on)}
            {...rangeNames(indicator, lens.refs)}
          />
        ))}
      </div>
      <output className="sr-only">{control.status}</output>
    </fieldset>
  );
}
