import type { ReactNode } from "react";
import { TermText } from "./TermText";
import type { Answer } from "../lib/score";
import { cx } from "../lib/cx";
import { useSlidingMark } from "../lib/useSlidingMark";

type AnswerToggleProps = {
  questionId: string;
  prompt: string;
  value: Answer;
  onChange: (value: Answer) => void;
  disabled?: boolean;
  /** Os termos que o bloco (o checklist) já marcou: cada sigla da pergunta leva a marca uma vez por bloco. */
  seen?: Set<string>;
  /** A resposta marcada é a automática (o dado), não a da pessoa: a pílula fica tracejada. */
  automatic?: boolean;
  /** O selo ao lado da pergunta ("Automática"). */
  tag?: ReactNode;
  /** O que vem embaixo das pílulas: de onde veio o dado, a divergência, o motivo do branco. */
  children?: ReactNode;
};

const OPTIONS = [
  { answer: true, label: "Sim" },
  { answer: false, label: "Não" },
] as const;

/**
 * Sim / Não em pílulas. Tocar na opção já marcada desfaz (volta para sem
 * resposta, que não conta na nota). O destaque escorrega entre as duas
 * (`useSlidingMark`, como o segmentado) e é o da escolha do app, a superfície
 * neutra um passo acima, igual para as duas: "Sim" não é "bom" nem "Não" é
 * "ruim", é só a resposta marcada. Verde e vermelho ficam para alta e baixa.
 */
export function AnswerToggle({
  questionId,
  prompt,
  value,
  onChange,
  disabled,
  seen,
  automatic = false,
  tag,
  children,
}: Readonly<AnswerToggleProps>) {
  const knob = useSlidingMark(String(value), questionId);
  return (
    <fieldset className={cx("answer", automatic && "answer--automatic")} aria-label={prompt}>
      <p className="answer__prompt">
        <TermText seen={seen}>{prompt}</TermText>
        {tag}
      </p>
      <div className="answer__pills">
        {OPTIONS.map((option) => {
          const active = value === option.answer;
          return (
            <button
              key={option.label}
              type="button"
              className={cx("answer__pill", active && "is-active")}
              aria-pressed={active}
              disabled={disabled}
              onClick={() => onChange(active ? null : option.answer)}
            >
              {active && <span ref={knob} className="answer__knob segmented__knob" />}
              <span className="answer__label">{option.label}</span>
            </button>
          );
        })}
      </div>
      {children}
    </fieldset>
  );
}
