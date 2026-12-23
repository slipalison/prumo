import type { SealCalculated, SealScope } from "../../api/sealTypes";
import { GradeMark } from "./SealIcons";
import { besideCalculatedText, gradeOriginText, gradeWithOrigin, type ValidGrade } from "./sealGrades";
import { GRADE_TEXT } from "./sealText";
import "./seal.css";

type GradeOriginProps = {
  valid: ValidGrade;
  calculated: SealCalculated | null | undefined;
  /** `figure`: a resposta da seção do ativo; `row`: a célula de uma tabela, numa linha ("Instável, sua, pelo setor"). */
  size: "figure" | "row";
  /** O escopo da linha: a nota dada nele mesmo não repete onde foi dada. */
  at?: SealScope;
};

/** A nota que vale, com o desenho dela e a origem: a do Prumo ou a da pessoa, e o que a outra diz. */
export function GradeOrigin({ valid, calculated, size, at = "asset" }: Readonly<GradeOriginProps>) {
  if (size === "row") {
    return (
      <span className="grade-origin grade-origin--row">
        <GradeMark grade={valid.grade} />
        <span>{gradeWithOrigin(valid, at)}</span>
      </span>
    );
  }
  const beside = besideCalculatedText(valid, calculated);
  return (
    <>
      <p className="seal-criterion__value grade-origin grade-origin--figure">
        <GradeMark grade={valid.grade} size={22} />
        {GRADE_TEXT[valid.grade]}
      </p>
      <p className="grade-origin__source">{gradeOriginText(valid)}</p>
      {beside && <p className="seal-criterion__detail">{beside}</p>}
    </>
  );
}
