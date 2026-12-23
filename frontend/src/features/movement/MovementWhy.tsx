import { useId, type ReactNode } from "react";
import type { AssetMovement, MovementDay } from "../../api/movementTypes";
import { InfoTip } from "../../components/InfoTip";
import { TermText } from "../../components/TermText";
import type { Money } from "../../lib/money";
import type { TermMark } from "../../lib/termPieces";
import { DayRuler } from "./DayRuler";
import { MovementBlock, type HeadingTag } from "./MovementBlock";
import { dayNotes, whySteps, type WhyStep, type WhyStepId } from "./movementStory";
import { READING_LABEL, TIP } from "./movementText";
import { RatioBars } from "./RatioBars";
import "./movement.css";

/** O termo de cada pergunta: cada um é marcado uma vez no bloco. */
const QUESTION_TERM: Record<WhyStepId, TermMark> = {
  price: { word: "costuma", id: "o-que-costuma" },
  average: { word: "preço médio do dia", id: "preco-medio-dia" },
  trades: { word: "negócios", id: "numero-negocios" },
  volume: { word: "volume", id: "volume" },
  issued: { word: "emitidas", id: "titulos-emitidos" },
};

const MARKET: readonly TermMark[] = [{ word: "o mercado", id: "mercado-mediana" }];

function Step({ step }: Readonly<{ step: WhyStep }>) {
  return (
    <li className="movement-why__step" data-decided={step.decided || undefined}>
      <p className="movement-why__head">
        <span className="movement-why__question">
          <TermText text={step.question} marks={[QUESTION_TERM[step.id]]} />
        </span>
        <span className="movement-why__result">
          <span className="sr-only"> </span>
          {step.result}
          <span className="sr-only">.</span>
        </span>
      </p>
      <p className="movement-why__text">
        {step.decided && (
          <>
            <span className="movement-why__tag">Definiu a leitura</span>{" "}
          </>
        )}
        {step.id === "price" ? <TermText text={step.text} marks={MARKET} /> : step.text}
        {step.id === "issued" && <InfoTip label={TIP.issued.label}>{TIP.issued.text}</InfoTip>}
      </p>
    </li>
  );
}

type ColumnProps = Readonly<{ name: string; start: number; steps: readonly WhyStep[]; children: ReactNode }>;

function Column({ name, start, steps, children }: ColumnProps) {
  const id = useId();
  return (
    <div className="movement-why__column">
      <p id={id} className="eyebrow">
        {name}
      </p>
      <ol className="movement-why__steps" aria-labelledby={id} start={start} style={{ counterReset: `step ${start - 1}` }}>
        {steps.map((step) => (
          <Step key={step.id} step={step} />
        ))}
      </ol>
      {children}
    </div>
  );
}

type MovementWhyProps = { movement: AssetMovement; day: MovementDay; money: Money; titleAs: HeadingTag };

/**
 * O porquê em cinco perguntas, com o resultado à direita: lendo só os
 * resultados, a conta fecha. As duas do preço ficam com a régua do dia; as três
 * dos negócios, com as barras contra o normal.
 */
export function MovementWhy({ movement, day, money, titleAs }: Readonly<MovementWhyProps>) {
  const steps = whySteps(day, movement.group, money);
  const notes = dayNotes(day, movement.judicial_recovery, money);
  return (
    <MovementBlock title={`Por que ${READING_LABEL[day.reading]}`} titleAs={titleAs} className="movement-why">
      <div className="movement-why__columns">
        <Column name="O preço" start={1} steps={steps.slice(0, 2)}>
          <DayRuler day={day} />
        </Column>
        <Column name="Os negócios" start={3} steps={steps.slice(2)}>
          <RatioBars day={day} money={money} />
        </Column>
      </div>
      {notes.length > 0 && (
        <ul className="movement-why__notes" aria-label="O que mais houve no dia">
          {notes.map((note) => (
            <li key={note}>{note}</li>
          ))}
        </ul>
      )}
    </MovementBlock>
  );
}
