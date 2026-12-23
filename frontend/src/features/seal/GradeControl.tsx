import type { SealGrade } from "../../api/sealTypes";
import { BackToCalculated } from "./BackToCalculated";
import { GradePicker } from "./GradePicker";
import { SealLineText } from "./SealLineText";
import type { SealLine } from "./useSealFlow";
import "./seal.css";

type GradeControlProps = {
  /** A âncora das pílulas: por ela chegam o salto e o foco de volta. */
  id: string;
  /** O que recebe a nota: "Financeiro", "Bancos", "AAAA4". */
  name: string;
  /** A nota da pessoa aqui; `null` sem ela. */
  own: SealGrade | null;
  /** A que vale sem ela (a calculada ou a de um escopo mais amplo), com a frase que a explica. */
  inherited: { grade: SealGrade; text: string } | null;
  /** O que se lê embaixo das pílulas quando não há herança a explicar ("Calculadas neste setor: …"). */
  rest?: string;
  /** O que o botão de voltar diz (`backText`). */
  back: string;
  line: SealLine | undefined;
  onChange: (grade: SealGrade | null) => void;
};

/**
 * As pílulas, o que vale sem a nota da pessoa (ou o botão de voltar, com ela) e
 * a linha de "Gravado". O lugar embaixo das pílulas é um só, da altura do botão:
 * dar e tirar a nota não empurra o que vem depois.
 */
export function GradeControl({ id, name, own, inherited, rest = "", back, line, onChange }: Readonly<GradeControlProps>) {
  const text = inherited?.text ?? rest;
  return (
    <div className="grade-control">
      <GradePicker id={id} name={name} value={own} inherited={own ? null : inherited} onChange={onChange} />
      <div className="grade-rest">
        {own && <BackToCalculated text={back} pickerId={id} onBack={() => onChange(null)} />}
        {!own && text && (
          // A frase da tracejada já é a descrição da pílula: o leitor de tela não a ouve duas vezes.
          <p className="grade-rest__text" aria-hidden={inherited ? true : undefined}>
            {text}
          </p>
        )}
      </div>
      <SealLineText line={line} />
    </div>
  );
}
