import { IconChevronDown } from "../../components/icons";
import type { SealGrade } from "../../api/sealTypes";
import { cx } from "../../lib/cx";
import { GradePicker } from "./GradePicker";
import { exceptionsText, gradeAt, rowDetail, type GradeIndex, type GradeRow } from "./sealGrades";
import { StateMark } from "./SealIcons";
import { SealLineText } from "./SealLineText";
import { pickerIdOf } from "./sealRowIds";
import { counted, GRADE_TEXT, stateText } from "./sealText";
import type { SealFlow } from "./useSealFlow";

type SealGradeRowProps = {
  row: GradeRow;
  /** Há ativo da pessoa nesta linha ainda sem nota nenhuma. */
  missing: boolean;
  index: GradeIndex;
  flow: SealFlow;
  onGrade: (row: GradeRow, grade: SealGrade | null) => void;
  open?: ReadonlySet<string>;
  onToggle?: (row: GradeRow) => void;
};

/** Um setor de empresa ou um segmento de FII: nome, papéis que alcança, as três notas e, no setor, os segmentos. */
export function SealGradeRow({ row, missing, index, flow, onGrade, open, onToggle }: Readonly<SealGradeRowProps>) {
  const pickerId = pickerIdOf(row.id);
  const listId = `${pickerId}-segmentos`;
  const isOpen = open?.has(row.id) ?? false;
  const exceptions = exceptionsText(row, index);
  // O nome acessível começa pelo texto à vista: quem comanda por voz diz o que lê.
  const segments = counted(row.segments.length, ["segmento", "segmentos"]);
  return (
    <li className={cx("grade-row", isOpen && "is-open")}>
      <div className={cx("grade-row__main", row.segments.length === 0 && "grade-row__main--single")}>
        <p className="grade-row__name">{row.name}</p>
        <p className="grade-row__detail">{[rowDetail(row, index), exceptions].filter(Boolean).join(" · ")}</p>
        {row.segments.length > 0 && onToggle && (
          <button
            type="button"
            className="link-btn grade-row__toggle"
            aria-expanded={isOpen}
            aria-controls={listId}
            aria-label={`${segments}: Dar nota por segmento de ${row.name}`}
            onClick={() => onToggle(row)}
          >
            {segments}
            <IconChevronDown width={16} height={16} className="grade-row__chevron" />
          </button>
        )}
        <div className="grade-row__picker">
          <GradePicker id={pickerId} name={row.name} value={gradeAt(index, row.scope, row.key)} onChange={(grade) => onGrade(row, grade)} />
          <SealLineText line={flow.lines[row.id]}>{missing && <MissingGrade />}</SealLineText>
        </div>
      </div>
      <div id={listId} hidden={!isOpen}>
        {isOpen && (
          <ul className="grade-row__segments">
            {row.segments.map((segment) => (
              <SegmentRow key={segment.id} row={segment} sectorGrade={gradeAt(index, "sector", row.key)} index={index} flow={flow} onGrade={onGrade} />
            ))}
          </ul>
        )}
      </div>
    </li>
  );
}

/** O mesmo sinal do critério sem nota na página do ativo: o círculo aberto e a mesma frase. */
function MissingGrade() {
  return (
    <span className="seal-line__part seal-line__part--missing">
      <StateMark state="missing" size={14} />
      {stateText("segment", "missing")}
    </span>
  );
}

type SegmentRowProps = {
  row: GradeRow;
  sectorGrade: SealGrade | null;
  index: GradeIndex;
  flow: SealFlow;
  onGrade: (row: GradeRow, grade: SealGrade | null) => void;
};

/** Um segmento dentro do setor: herda a nota do setor (tracejada) até ganhar a própria. */
function SegmentRow({ row, sectorGrade, index, flow, onGrade }: Readonly<SegmentRowProps>) {
  const own = gradeAt(index, "segment", row.key);
  const inherited = !own && sectorGrade ? { grade: sectorGrade, text: `Igual ao setor: ${GRADE_TEXT[sectorGrade]}` } : null;
  return (
    <li className="grade-row__main grade-row__main--segment">
      <p className="grade-row__name">{row.name}</p>
      <p className="grade-row__detail">{rowDetail(row, index)}</p>
      <div className="grade-row__picker">
        <GradePicker id={pickerIdOf(row.id)} name={row.name} value={own} inherited={inherited} onChange={(grade) => onGrade(row, grade)} />
        <SealLineText line={flow.lines[row.id]}>
          <SegmentRest own={own} inherited={inherited} onClear={() => onGrade(row, null)} />
        </SealLineText>
      </div>
    </li>
  );
}

/** O que a linha do segmento diz em repouso: a nota própria, a do setor, ou que não há. */
function SegmentRest({ own, inherited, onClear }: Readonly<{ own: SealGrade | null; inherited: { text: string } | null; onClear: () => void }>) {
  if (own) {
    return (
      <>
        <span className="seal-line__part">Nota própria ·</span>
        <button type="button" className="link-btn seal-line__action" onClick={onClear}>
          Usar a do setor
        </button>
      </>
    );
  }
  if (!inherited) return <span className="seal-line__part">Sem nota</span>;
  return (
    <span className="seal-line__part" aria-hidden="true">
      {inherited.text}
    </span>
  );
}
