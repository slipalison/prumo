import { useId } from "react";
import { SEAL_GRADES, type SealGrade } from "../../api/sealTypes";
import { cx } from "../../lib/cx";
import { useSlidingMark } from "../../lib/useSlidingMark";
import { GradeMark } from "./SealIcons";
import { gradeNoteId } from "./sealRowIds";
import { GRADE_TEXT } from "./sealText";
import "./seal.css";

type GradePickerProps = {
  /** O que recebe a nota: "Financeiro", "Bancos", "AAAA4". */
  name: string;
  /** A nota própria; `null` sem ela. */
  value: SealGrade | null;
  /** A nota que vale aqui sem a pessoa ter escolhido (a calculada, a do setor ou a do segmento), com a frase que a explica. */
  inherited?: { grade: SealGrade; text: string } | null;
  onChange: (grade: SealGrade | null) => void;
  /** A âncora do grupo (o salto de `?setor=` e de "Dar a nota de estabilidade" põe o foco na primeira pílula). */
  id?: string;
};

/**
 * Estável, Intermediário ou Instável, no desenho das pílulas do checklist. As
 * três são neutras, sem cor; o ícone descreve o quanto o resultado balança, não
 * julga: nenhuma é certa nem errada. Cheia é a da pessoa; tracejada, a que vale
 * sem ela ter escolhido (a calculada ou a de um escopo mais amplo), sem
 * `aria-pressed`: tocar nela grava a mesma como da pessoa. Tocar na cheia tira a
 * nota.
 *
 * O nome da pílula é só a palavra, a que se diz por voz. Como "estável" e
 * "instável" soam quase iguais, a descrição é a linha da nota no `GradeGuide`
 * da mesma tela: a resposta e o significado.
 */
export function GradePicker({ name, value, inherited = null, onChange, id }: Readonly<GradePickerProps>) {
  const knob = useSlidingMark(String(value), name);
  const noteId = useId();
  return (
    <fieldset id={id} className="grade-picker" aria-label={`Nota de estabilidade: ${name}`} aria-describedby={inherited ? noteId : undefined}>
      <div className="answer__pills grade-picker__pills">
        {SEAL_GRADES.map((grade) => {
          const active = value === grade;
          const fromAbove = !active && inherited?.grade === grade;
          return (
            <button
              key={grade}
              type="button"
              className={cx("answer__pill", "grade-picker__pill", active && "is-active", fromAbove && "is-inherited")}
              aria-pressed={active}
              aria-describedby={fromAbove ? `${noteId} ${gradeNoteId(grade)}` : gradeNoteId(grade)}
              onClick={() => onChange(active ? null : grade)}
            >
              {active && <span ref={knob} className="answer__knob segmented__knob" />}
              <span className="answer__label grade-picker__label">
                <GradeMark grade={grade} />
                {GRADE_TEXT[grade]}
              </span>
            </button>
          );
        })}
      </div>
      {inherited && (
        <span id={noteId} className="sr-only">
          {inherited.text}
        </span>
      )}
    </fieldset>
  );
}
