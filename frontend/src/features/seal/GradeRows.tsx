import { SealGradeRow } from "./SealGradeRow";
import type { GradeIndex, GradeRow } from "./sealGrades";
import type { SealGrade } from "../../api/sealTypes";
import type { SealFlow } from "./useSealFlow";

export type GradeRowsProps = {
  rows: readonly GradeRow[];
  /** As linhas que são da pessoa, decididas ao abrir a página: nada muda de grupo enquanto ela toca. */
  mine: ReadonlySet<string>;
  /** Os nomes dos dois grupos ("Da sua carteira e dos seguidos", "Os outros setores"). */
  others: string;
  /** O nome do grupo único, quando não deu para ler os ativos da pessoa. */
  all?: string;
  /** As linhas com ativo da pessoa ainda sem nota nenhuma. */
  missing: ReadonlySet<string>;
  index: GradeIndex;
  flow: SealFlow;
  onGrade: (row: GradeRow, grade: SealGrade | null) => void;
  /** Os setores abertos. */
  open?: ReadonlySet<string>;
  onToggle?: (row: GradeRow) => void;
};

/**
 * As linhas de nota em dois grupos: primeiro o que a pessoa tem ou segue,
 * depois o resto da B3. Sem ativo dela, um grupo só, sem título.
 */
export function GradeRows({ rows, mine, missing, others, all, ...shared }: Readonly<GradeRowsProps>) {
  const own = rows.filter((row) => mine.has(row.id));
  const rest = rows.filter((row) => !mine.has(row.id));
  const list = (items: readonly GradeRow[]) => (
    <ul className="grade-rows">
      {items.map((row) => (
        <SealGradeRow key={row.id} row={row} missing={missing.has(row.id)} {...shared} />
      ))}
    </ul>
  );
  if (own.length === 0) {
    return (
      <>
        {all && <h3 className="grade-rows__group">{all}</h3>}
        {list(rest)}
      </>
    );
  }
  return (
    <>
      <h3 className="grade-rows__group">Da sua carteira e dos seguidos</h3>
      {list(own)}
      {rest.length > 0 && (
        <>
          <h3 className="grade-rows__group">{others}</h3>
          {list(rest)}
        </>
      )}
    </>
  );
}
