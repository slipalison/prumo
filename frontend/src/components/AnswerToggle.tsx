import { motion } from "motion/react";
import { TermText } from "./TermText";
import type { Answer } from "../lib/score";
import { cx } from "../lib/cx";
import { SPRING } from "../lib/motion";

type AnswerToggleProps = {
  questionId: string;
  prompt: string;
  value: Answer;
  onChange: (value: Answer) => void;
  disabled?: boolean;
  /** Os termos que o bloco (o checklist) já marcou: cada sigla da pergunta leva a marca uma vez por bloco. */
  seen?: Set<string>;
};

const OPTIONS = [
  { answer: true, label: "Sim" },
  { answer: false, label: "Não" },
] as const;

/**
 * Sim / Não em pílulas. Tocar na opção já marcada desfaz (volta para sem
 * resposta, que não conta na nota). O destaque escorrega entre as duas e é o
 * da escolha do app (o dourado do segmentado), igual para as duas: "Sim" não
 * é "bom" nem "Não" é "ruim", é só a resposta marcada. Verde e vermelho ficam
 * para alta e baixa.
 */
export function AnswerToggle({ questionId, prompt, value, onChange, disabled, seen }: Readonly<AnswerToggleProps>) {
  return (
    <fieldset className="answer" aria-label={prompt}>
      <p className="answer__prompt">
        <TermText seen={seen}>{prompt}</TermText>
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
              {active && (
                <motion.span
                  layoutId={`answer-knob-${questionId}`}
                  className="answer__knob segmented__knob"
                  transition={SPRING.snappy}
                />
              )}
              <span className="answer__label">{option.label}</span>
            </button>
          );
        })}
      </div>
    </fieldset>
  );
}
