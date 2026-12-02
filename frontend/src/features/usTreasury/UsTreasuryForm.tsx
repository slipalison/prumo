import { useId, useState, type ReactNode, type SubmitEvent } from "react";
import { errorMessage } from "../../api/client";
import type { Asset } from "../../api/types";
import { useCreateTreasury, useTreasuryLookup } from "../../api/usTreasury";
import type { CreateTreasuryRequest, TreasuryLookup } from "../../api/usTreasuryTypes";
import { MagneticButton } from "../../components/MagneticButton";
import { ScoreSlider } from "../../components/ScoreSlider";
import { Term } from "../../components/Term";
import { isoDay } from "../../lib/dates";
import { parseDecimal } from "../../lib/format";
import { MaskedInput } from "../ledger/TransactionForm";
import { todayIso } from "../ledger/kinds";
import {
  cleanCusip,
  couponText,
  CUSIP_PROBLEM_TEXT,
  cusipProblem,
  faceProblem,
  KIND_HINT,
  KIND_LABEL,
  priceText,
  rateText,
  ratioSourceText,
} from "./usTreasuryStory";
import { RatioSource } from "./UsTreasurySection";
import "./usTreasury.css";

type UsTreasuryFormProps = {
  /** O que vem antes dos campos (a escolha da classe e do jeito de cadastrar). */
  header: ReactNode;
  submitLabel: string;
  onCreated: (asset: Asset) => void;
};

/** A prévia do título do CUSIP: tipo, cupom, vencimento e o preço de hoje, se a curva já está no Prumo. */
function Preview({ data }: Readonly<{ data: TreasuryLookup }>) {
  const { security, valuation } = data;
  return (
    <div className="ust-preview" aria-live="polite">
      <p className="ust-preview__name">{security.name}</p>
      <p className="field__hint">
        {KIND_LABEL[security.kind]}: {KIND_HINT[security.kind]}. {couponText(security)}; vence em {isoDay(security.maturity, true)}.
      </p>
      {valuation ? (
        <>
          <p className="field__hint">
            Hoje: <Term id="preco-limpo-sujo">preço limpo</Term> {priceText(valuation.clean)} por US$ 100 de face,{" "}
            <Term id="ytm">YTM</Term> {rateText(valuation.yield_percent)} ao ano.
          </p>
          <RatioSource text={ratioSourceText(valuation)} />
        </>
      ) : (
        <p className="field__hint">O preço do dia chega depois do cadastro, pela curva do Tesouro americano.</p>
      )}
    </div>
  );
}

/**
 * O cadastro do Treasury americano na Renda Fixa Internacional: o CUSIP
 * (conferido aqui pelo dígito verificador antes de ir ao servidor), o valor
 * de face em múltiplos de US$ 100 e, com ele, a data e o preço limpo da
 * compra. O câmbio é opcional: sem ele, o servidor usa o dólar guardado do dia.
 */
export function UsTreasuryForm({ header, submitLabel, onCreated }: Readonly<UsTreasuryFormProps>) {
  const ids = {
    cusip: useId(),
    face: useId(),
    date: useId(),
    price: useId(),
    fx: useId(),
    score: useId(),
  };
  const [cusipText, setCusipText] = useState("");
  const [faceText, setFaceText] = useState("");
  const [date, setDate] = useState(todayIso());
  const [priceInput, setPriceInput] = useState("");
  const [fxText, setFxText] = useState("");
  const [score, setScore] = useState(5);
  const create = useCreateTreasury();

  const cusip = cleanCusip(cusipText);
  const problem = cusipProblem(cusip);
  const lookup = useTreasuryLookup(problem === null ? cusip : null);
  const face = parseDecimal(faceText) ?? 0;
  const faceError = faceText === "" ? null : faceProblem(face);
  const purchasePrice = parseDecimal(priceInput);
  const fx = parseDecimal(fxText);
  const tips = lookup.data?.security.kind === "tips";
  const valid = problem === null && lookup.data !== undefined && faceError === null;

  const submit = (event: SubmitEvent) => {
    event.preventDefault();
    if (!valid || create.isPending) return;
    const body: CreateTreasuryRequest = { cusip, face_value: face, score_override: score };
    if (face > 0) {
      body.purchase_date = date;
      if (purchasePrice !== null && purchasePrice > 0) body.purchase_price = purchasePrice;
      if (fx !== null && fx > 0) body.fx_rate = fx;
    }
    create.mutate(body, { onSuccess: onCreated });
  };

  return (
    <form className="asset-form" onSubmit={submit} noValidate>
      {header}
      <div className="field">
        <label htmlFor={ids.cusip} className="field__label">
          <Term id="cusip">CUSIP</Term> do título
        </label>
        <input
          id={ids.cusip}
          className="text-input ust-cusip"
          type="text"
          autoComplete="off"
          spellCheck={false}
          maxLength={11}
          placeholder="91282CJN2"
          data-autofocus=""
          aria-invalid={cusip.length === 9 && problem !== null}
          aria-describedby={`${ids.cusip}-hint`}
          value={cusipText}
          onChange={(event) => setCusipText(event.target.value)}
        />
        <p id={`${ids.cusip}-hint`} className={problem && cusip.length >= 9 ? "form-error" : "field__hint"}>
          {problem && cusip.length >= 9
            ? CUSIP_PROBLEM_TEXT[problem]
            : "Os 9 caracteres do extrato da corretora ou do TreasuryDirect. Bill, Note, Bond e TIPS."}
        </p>
      </div>
      {lookup.isPending && problem === null && <p className="field__hint">Consultando o Tesouro americano…</p>}
      {lookup.isError && (
        <p className="form-error" role="alert">
          {errorMessage(lookup.error)}
        </p>
      )}
      {lookup.data && <Preview data={lookup.data} />}

      <div className="field">
        <label htmlFor={ids.face} className="field__label">
          Valor de face (US$)
        </label>
        <MaskedInput
          id={ids.face}
          value={faceText}
          onChange={setFaceText}
          mask="US$ ••••"
          placeholder="5.000"
          aria-describedby={`${ids.face}-hint`}
        />
        <p id={`${ids.face}-hint`} className={faceError ? "form-error" : "field__hint"}>
          {faceError ?? "Em múltiplos de US$ 100. Ainda não comprou? Deixe vazio: ele entra na divisão do aporte pela nota."}
        </p>
      </div>
      {face > 0 && faceError === null && (
        <>
          <div className="field">
            <label htmlFor={ids.date} className="field__label">
              Data da compra (liquidação)
            </label>
            <input
              id={ids.date}
              className="text-input"
              type="date"
              max={todayIso()}
              value={date}
              onChange={(event) => setDate(event.target.value)}
            />
          </div>
          <div className="field">
            <label htmlFor={ids.price} className="field__label">
              <Term id="preco-limpo-sujo">Preço limpo</Term> pago, por US$ 100 de face (opcional)
            </label>
            <MaskedInput id={ids.price} value={priceInput} onChange={setPriceInput} mask={null} placeholder="99,50" />
            <p className="field__hint">
              {tips
                ? "No TIPS, o preço real (sem a correção): o Prumo aplica o index ratio do dia e soma os juros acumulados."
                : "O Prumo soma os juros acumulados até a data. Sem o preço, a rentabilidade aparece quando você informar."}
            </p>
          </div>
          <div className="field">
            <label htmlFor={ids.fx} className="field__label">
              Câmbio do dia da compra, em R$ por US$ (opcional)
            </label>
            <MaskedInput id={ids.fx} value={fxText} onChange={setFxText} mask={null} placeholder="5,40" />
            <p className="field__hint">Vazio: o dólar de fechamento do dia que o Prumo já guarda.</p>
          </div>
        </>
      )}

      <ScoreSlider
        id={ids.score}
        value={score}
        onChange={setScore}
        hint="Esta classe não tem checklist. Nota 0 ainda recebe aporte, com o menor peso (nota + 1)."
      />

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
