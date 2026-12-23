import type { SealCalculated, SealScope } from "../../api/sealTypes";
import { CellPair } from "./CellPair";
import { GradeMark } from "./SealIcons";
import { besideCalculatedText, gradeOriginText, gradeWithOrigin, originWord, type ValidGrade } from "./sealGrades";
import { GRADE_TEXT } from "./sealText";
import "./seal.css";

type GradeOriginProps = {
  valid: ValidGrade;
  calculated: SealCalculated | null | undefined;
  /** `figure`: a resposta da seção do ativo; `row`: a célula de uma tabela, com a nota em cima e a origem embaixo ("Instável" e "sua, pelo setor"). */
  size: "figure" | "row";
  /** O escopo da linha: a nota dada nele mesmo não repete onde foi dada. */
  at?: SealScope;
};

/** A nota que vale, com o desenho dela e a origem: a do Prumo ou a da pessoa, e o que a outra diz. */
export function GradeOrigin({ valid, calculated, size, at = "asset" }: Readonly<GradeOriginProps>) {
  if (size === "row") {
    return <CellPair icon={<GradeMark grade={valid.grade} />} lead={GRADE_TEXT[valid.grade]} detail={originWord(valid, at)} spoken={gradeWithOrigin(valid, at)} />;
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
