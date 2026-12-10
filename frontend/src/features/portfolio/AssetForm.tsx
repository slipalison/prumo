import { useId, useState, type SubmitEvent } from "react";
import { useAssetAnswers } from "../../api/answers";
import type { AnswersTarget } from "../../api/answersTypes";
import { errorMessage } from "../../api/client";
import { useCreateAsset } from "../../api/queries";
import type { Asset, AssetClass, CreateAssetRequest, SymbolSuggestion } from "../../api/types";
import { MagneticButton } from "../../components/MagneticButton";
import { MoneyInput } from "../../components/MoneyInput";
import { QuantityInput } from "../../components/QuantityInput";
import { ScoreSlider } from "../../components/ScoreSlider";
import {
  acceptsB3Listing,
  ASSET_CLASSES,
  CLASS_META,
  classColor,
  guessClassFromSymbol,
  looksLikeB3Ticker,
  unitOf,
} from "../../lib/assetClasses";
import { cx } from "../../lib/cx";
import { useDebouncedValue } from "../../lib/useDebouncedValue";
import { bringHint, bringLabel } from "../answers/answersStory";
import { UsTreasuryForm } from "../usTreasury/UsTreasuryForm";
import { SymbolCombobox } from "./SymbolCombobox";

type AssetFormProps = {
  initialClass?: AssetClass;
  initialSymbol?: string;
  submitLabel?: string;
  onCreated: (asset: Asset) => void;
};

/** Os dois jeitos de cadastrar renda fixa: por valor ou o título do Tesouro (o daqui ou o americano). */
const MODES: Partial<Record<AssetClass, ReadonlyArray<{ bond: boolean; label: string }>>> = {
  fixed_income: [
    { bond: false, label: "Por valor (CDB, LCI…)" },
    { bond: true, label: "Tesouro Direto" },
  ],
  intl_fixed_income: [
    { bond: false, label: "Por valor" },
    { bond: true, label: "Treasury americano (CUSIP)" },
  ],
};

function cleanSymbol(text: string): string {
  return text.trim().toUpperCase().replace(/\.SA$/, "");
}

/** O que o formulário tem na hora de enviar, com a classe, a unidade e a B3 já resolvidas. */
type AssetDraft = {
  assetClass: AssetClass;
  symbol: string;
  displayName: string;
  amount: number;
  invested: number;
  units: number;
  averagePrice: number;
  score: number;
  treasuryKey: string | null;
  valueBased: boolean;
  treasury: boolean;
  needsManualScore: boolean;
  listedOnB3: boolean;
  /** Levar as respostas de estudo do símbolo (o interruptor ligado, com respostas guardadas). */
  bringStudyAnswers: boolean;
};

/** O mínimo para cadastrar: o nome (por valor), o título escolhido (Tesouro) ou o ticker. */
function isComplete(draft: AssetDraft): boolean {
  if (draft.valueBased) return draft.displayName.trim().length > 0;
  if (draft.treasury) return draft.treasuryKey !== null;
  return cleanSymbol(draft.symbol).length > 0;
}

/** O preço médio de entrada só vai com posição e preço informados. */
function entryCost(units: number, averagePrice: number) {
  return units > 0 && averagePrice > 0 ? { average_price: averagePrice } : {};
}

/** O corpo do `POST /assets`: renda fixa por valor, título do Tesouro ou ativo com ticker. */
function createRequest(draft: AssetDraft): CreateAssetRequest {
  if (draft.valueBased) {
    return {
      asset_class: draft.assetClass,
      display_name: draft.displayName.trim(),
      amount: draft.amount,
      score_override: draft.score,
      ...(draft.amount > 0 && draft.invested > 0 ? { invested: draft.invested } : {}),
    };
  }
  if (draft.treasury && draft.treasuryKey) {
    return {
      asset_class: draft.assetClass,
      symbol: draft.treasuryKey,
      treasury: true,
      quantity: draft.units,
      score_override: draft.score,
      ...entryCost(draft.units, draft.averagePrice),
    };
  }
  return {
    asset_class: draft.assetClass,
    symbol: cleanSymbol(draft.symbol),
    quantity: draft.units,
    ...(draft.displayName ? { display_name: draft.displayName } : {}),
    ...(draft.needsManualScore ? { score_override: draft.score } : {}),
    ...(draft.listedOnB3 ? { listed_on_b3: true } : {}),
    ...(draft.bringStudyAnswers ? { bring_study_answers: true } : {}),
    ...entryCost(draft.units, draft.averagePrice),
  };
}

/**
 * De onde vêm as respostas de estudo do papel que está sendo cadastrado: ação e
 * FII da B3 pelos seguidos, ação e REIT dos EUA pela lista de estudo (`null`
 * nas classes sem questionário, por valor, Tesouro e BDR da B3).
 */
function studyTargetOf(assetClass: AssetClass, symbol: string, listedOnB3: boolean): AnswersTarget | null {
  if (symbol.length === 0) return null;
  if (assetClass === "br_stocks" || assetClass === "br_reits") return { symbol, market: "b3" };
  if (listedOnB3) return null;
  if (assetClass === "intl_stocks" || assetClass === "us_reits") return { symbol, market: "us", usClass: assetClass };
  return null;
}

/**
 * As respostas de estudo do ticker escrito, lidas depois de a pessoa parar de
 * digitar; `null` sem resposta guardada, com o papel já na carteira ou quando
 * o cadastro é por valor ou Tesouro (`skip`).
 */
function useStudiedAnswers(assetClass: AssetClass, symbol: string, listedOnB3: boolean, skip: boolean) {
  const typed = useDebouncedValue(cleanSymbol(symbol), 400);
  const target = skip ? null : studyTargetOf(assetClass, typed, listedOnB3);
  const { data } = useAssetAnswers(target ?? { symbol: "", market: "b3" }, target !== null);
  if (!data || data.in_portfolio || data.counts.mine === 0) return null;
  return data;
}

type BringProps = { id: string; symbol: string; count: number; score: number; checked: boolean; onChange: (on: boolean) => void };

/** "Levar as minhas 12 respostas do questionário", ligado por padrão, com a consequência embaixo (designer.md § 2.3). */
function BringAnswers({ id, symbol, count, score, checked, onChange }: Readonly<BringProps>) {
  return (
    <div className="switch-row asset-form__bring">
      <label htmlFor={id} className="switch-row__label">
        {bringLabel(count)} <span className="field__hint">{bringHint(symbol, score)}</span>
      </label>
      <input id={id} type="checkbox" role="switch" className="switch" checked={checked} onChange={(event) => onChange(event.target.checked)} />
    </div>
  );
}

/**
 * Adicionar ativo com o mínimo de campos: ticker (com autocompletar) e
 * quantidade. Renda fixa troca para nome + valor. Cripto e renda fixa pedem a
 * nota de confiança, porque não têm checklist.
 *
 * Quantidade 0 vale: o ativo que a pessoa ainda não comprou entra na lista com
 * a nota, e o aporte já o considera na divisão da classe.
 */
export function AssetForm({ initialClass, initialSymbol, submitLabel = "Adicionar à carteira", onCreated }: Readonly<AssetFormProps>) {
  const ids = {
    symbol: useId(),
    quantity: useId(),
    name: useId(),
    amount: useId(),
    score: useId(),
    b3: useId(),
    averagePrice: useId(),
    invested: useId(),
    bring: useId(),
  };
  const [assetClass, setAssetClass] = useState<AssetClass>(initialClass ?? "br_stocks");
  const [classTouched, setClassTouched] = useState(Boolean(initialClass));
  const [symbol, setSymbol] = useState(initialSymbol ?? "");
  const [displayName, setDisplayName] = useState("");
  const [quantity, setQuantity] = useState(0);
  const [amount, setAmount] = useState(0);
  // Custo de entrada, opcional: sem ele o saldo inicial fica de custo
  // desconhecido e a rentabilidade não aparece até a pessoa informar.
  const [averagePrice, setAveragePrice] = useState(0);
  const [invested, setInvested] = useState(0);
  const [score, setScore] = useState(5);
  // "Negociado na B3": segue o formato do ticker até a pessoa mexer na chave.
  const [listedOnB3, setListedOnB3] = useState(false);
  const [b3Touched, setB3Touched] = useState(false);
  // Renda Fixa tem dois jeitos: por valor (CDB, LCI) ou um título do Tesouro
  // Direto, que se escolhe na busca e leva a chave dele. Renda Fixa
  // Internacional também: por valor ou o Treasury americano, pelo CUSIP.
  const [bondMode, setBondMode] = useState(false);
  const [treasuryKey, setTreasuryKey] = useState<string | null>(null);
  // As respostas de estudo do papel vão junto por padrão; a pessoa pode desligar.
  const [bring, setBring] = useState(true);
  const create = useCreateAsset();

  const meta = CLASS_META[assetClass];
  const treasury = bondMode && assetClass === "fixed_income";
  const usTreasury = bondMode && assetClass === "intl_fixed_income";
  const b3Choice = acceptsB3Listing(assetClass) && !treasury;
  // Título do Tesouro nunca é da B3; onde a chave existe, vale ela; sem chave, o ativo é da B3.
  const onB3 = !treasury && (!b3Choice || listedOnB3);
  const unit = unitOf(assetClass, onB3, treasury);
  const valueBased = unit === "value";
  const needsManualScore = meta.checklist === null;
  // O campo de cota inteira mostra o número arredondado; é ele que vai.
  const units = unit === "fraction" ? quantity : Math.round(quantity);
  const studied = useStudiedAnswers(assetClass, symbol, b3Choice && onB3, valueBased || treasury);
  const draft: AssetDraft = {
    assetClass,
    symbol,
    displayName,
    amount,
    invested,
    units,
    averagePrice,
    score,
    treasuryKey,
    valueBased,
    treasury,
    needsManualScore,
    listedOnB3: b3Choice && onB3,
    bringStudyAnswers: studied !== null && bring,
  };
  const valid = isComplete(draft);
  // O Tesouro troca o rótulo e o exemplo da busca.
  const comboboxText = treasury ? { label: "Título do Tesouro Direto", placeholder: "Tesouro IPCA+, Selic, Prefixado…" } : {};

  const handleSymbolChange = (text: string) => {
    setSymbol(text);
    setDisplayName("");
    setTreasuryKey(null);
    if (!classTouched && !bondMode) {
      const guess = guessClassFromSymbol(text);
      if (guess) setAssetClass(guess);
    }
    if (!b3Touched) setListedOnB3(looksLikeB3Ticker(text));
  };

  const handleSelect = (suggestion: SymbolSuggestion) => {
    // O campo mostra o nome do título; a chave (TD-IPCA-…) vai só no cadastro.
    setSymbol(suggestion.treasury ? suggestion.display_name : suggestion.symbol);
    setDisplayName(suggestion.display_name);
    setAssetClass(suggestion.suggested_class);
    setListedOnB3(suggestion.listed_on_b3);
    setB3Touched(false);
    setBondMode(suggestion.treasury);
    setTreasuryKey(suggestion.treasury ? suggestion.symbol : null);
  };

  const chooseClass = (next: AssetClass) => {
    setAssetClass(next);
    setClassTouched(true);
    if (next !== assetClass) {
      setBondMode(false);
      setTreasuryKey(null);
    }
  };

  const chooseFixedIncomeMode = (bond: boolean) => {
    setBondMode(bond);
    setTreasuryKey(null);
    setSymbol("");
    setDisplayName("");
  };

  const submit = (event: SubmitEvent) => {
    event.preventDefault();
    if (!valid || create.isPending) return;
    create.mutate(createRequest(draft), { onSuccess: onCreated });
  };

  const modes = MODES[assetClass];
  const header = (
    <>
      <fieldset className="chips-field">
        <legend className="field__label">Classe</legend>
        <div className="chips" role="radiogroup" aria-label="Classe do ativo">
          {ASSET_CLASSES.map((c) => (
            <button // NOSONAR: chip de escolha com Tab e clique em cada um; <input type="radio"> trocaria o teclado (setas mudam a classe)
              key={c}
              type="button"
              role="radio"
              aria-checked={c === assetClass}
              className={cx("chip", c === assetClass && "is-active")}
              style={{ ["--chip-color" as string]: classColor(c) }}
              onClick={() => chooseClass(c)}
            >
              <span className="chip__dot" aria-hidden="true" />
              {CLASS_META[c].shortLabel}
            </button>
          ))}
        </div>
      </fieldset>

      {modes && (
        <fieldset className="chips-field">
          <legend className="field__label">Como cadastrar</legend>
          <div className="chips" role="radiogroup" aria-label="Como cadastrar a renda fixa">
            {modes.map(({ bond, label }) => (
              <button // NOSONAR: chip de escolha, como o da classe acima; <input type="radio"> trocaria o teclado
                key={label}
                type="button"
                role="radio"
                aria-checked={bond === bondMode}
                className={cx("chip", bond === bondMode && "is-active")}
                style={{ ["--chip-color" as string]: classColor(assetClass) }}
                onClick={() => chooseFixedIncomeMode(bond)}
              >
                {label}
              </button>
            ))}
          </div>
        </fieldset>
      )}
    </>
  );

  if (usTreasury) return <UsTreasuryForm header={header} submitLabel={submitLabel} onCreated={onCreated} />;

  return (
    <form className="asset-form" onSubmit={submit} noValidate>
      {header}

      {b3Choice && (
        <div className="switch-row">
          <label htmlFor={ids.b3} className="switch-row__label">
            Negociado na B3{" "}
            <span className="field__hint">
              ETF ou BDR com ticker da B3, como um ETF de bitcoin em Cripto: cotado em reais, cota inteira.
            </span>
          </label>
          <input
            id={ids.b3}
            type="checkbox"
            role="switch"
            className="switch"
            checked={listedOnB3}
            onChange={(event) => {
              setListedOnB3(event.target.checked);
              setB3Touched(true);
            }}
          />
        </div>
      )}

      {valueBased ? (
        <>
          <div className="field">
            <label htmlFor={ids.name} className="field__label">
              Nome
            </label>
            <input
              id={ids.name}
              className="text-input"
              type="text"
              placeholder="CDB Banco X, LCI Banco Y…"
              data-autofocus=""
              value={displayName}
              onChange={(event) => setDisplayName(event.target.value)}
            />
          </div>
          <MoneyInput id={ids.amount} label="Quanto você tem hoje" value={amount} onChange={setAmount} />
          <p className="field__hint">Ainda não aplicou? Deixe zero: ele entra na divisão do aporte pela nota.</p>
          {amount > 0 && (
            <>
              <MoneyInput id={ids.invested} label="Quanto você aplicou (opcional)" value={invested} onChange={setInvested} />
              <p className="field__hint">Com ele, o Prumo mostra o rendimento. Dá para informar depois, em Lançamentos.</p>
            </>
          )}
        </>
      ) : (
        <>
          <SymbolCombobox
            id={ids.symbol}
            value={symbol}
            onChange={handleSymbolChange}
            onSelect={handleSelect}
            focusOnMount
            {...comboboxText}
          />
          {treasury && treasuryKey === null && (
            <p className="field__hint">Digite o tipo ou o ano e escolha o título na lista: o preço vem sozinho.</p>
          )}
          {displayName && !treasury && <p className="asset-form__picked">{displayName}</p>}
          <QuantityInput
            id={ids.quantity}
            label={treasury ? "Quantidade de títulos" : "Quantidade"}
            value={quantity}
            onChange={setQuantity}
            fractional={unit === "fraction"}
            hint={
              treasury
                ? "Pode ser fração, como 0,35. Ainda não comprou? Deixe 0: ele entra na divisão do aporte pela nota."
                : "Ainda não comprou? Deixe 0: ele entra na divisão do aporte pela nota."
            }
          />
          {units > 0 && (
            <>
              <MoneyInput id={ids.averagePrice} label="Preço médio (opcional)" value={averagePrice} onChange={setAveragePrice} />
              <p className="field__hint">Em reais, por unidade. Sem ele, a rentabilidade aparece quando você informar.</p>
            </>
          )}
        </>
      )}

      {needsManualScore && (
        <ScoreSlider
          id={ids.score}
          value={score}
          onChange={setScore}
          hint="Esta classe não tem checklist. Nota 0 ainda recebe aporte, com o menor peso (nota + 1)."
        />
      )}

      {studied && (
        <BringAnswers
          id={ids.bring}
          symbol={studied.symbol}
          count={studied.counts.mine}
          score={studied.score_so_far}
          checked={bring}
          onChange={setBring}
        />
      )}

      {create.isError && (
        <p className="form-error" role="alert">
          {errorMessage(create.error)}
        </p>
      )}

      <MagneticButton type="submit" disabled={!valid} loading={create.isPending} className="asset-form__submit">
        {submitLabel}
      </MagneticButton>
    </form>
  );
}
