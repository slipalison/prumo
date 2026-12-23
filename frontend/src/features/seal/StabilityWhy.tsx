import { useId } from "react";
import { TermById, TermText } from "../../components/TermText";
import type { TermMark } from "../../lib/termPieces";
import { GradeScale } from "./GradeScale";
import { GradeMark } from "./SealIcons";
import type { SegmentAccount, WhyStep } from "./stabilityStory";
import "./seal.css";

/** O que "a operação deu prejuízo" quer dizer, marcado uma vez por bloco, na primeira linha. */
const OPERATION: readonly TermMark[] = [{ word: "a operação deu prejuízo", id: "prejuizo-da-operacao" }];

/** O nome da linha que tem verbete. */
const STEP_TERM: Partial<Record<WhyStep["key"], string>> = { essential: "servico-essencial" };

type StabilityWhyProps = {
  /** O título da conta; sem ele, `label` dá o nome da lista. */
  title?: string;
  label?: string;
  steps: readonly WhyStep[];
  /** O segmento, para a régua da primeira linha. */
  account: SegmentAccount;
};

/**
 * A conta da nota calculada em linhas numeradas: o que se olhou, o resultado à
 * direita e a frase com os números. Lendo só os resultados, a conta fecha
 * ("Intermediário · Não · Sobe um degrau").
 */
export function StabilityWhy({ title, label, steps, account }: Readonly<StabilityWhyProps>) {
  const titleId = useId();
  return (
    <div className="stability-why">
      {title && (
        <p id={titleId} className="stability__title">
          {title}
        </p>
      )}
      <ol className="stability-why__steps" aria-labelledby={title ? titleId : undefined} aria-label={title ? undefined : label}>
        {steps.map((step) => (
          <li key={step.key} className="stability-why__step">
            <p className="stability-why__head">
              <span className="stability-why__label">
                <TermById id={STEP_TERM[step.key]}>{step.label}</TermById>
              </span>
              <span className="stability-why__result">
                <span className="sr-only">, </span>
                {step.grade && <GradeMark grade={step.grade} />}
                {step.result}
                <span className="sr-only">.</span>
              </span>
            </p>
            <p className="stability-why__text">{step.key === "segment" ? <TermText text={step.text} marks={OPERATION} /> : step.text}</p>
            {step.key === "segment" && <GradeScale account={account} />}
            {step.note && <p className="stability-why__note">{step.note}</p>}
          </li>
        ))}
      </ol>
    </div>
  );
}
