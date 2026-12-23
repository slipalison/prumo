import { IconChevronDown } from "../../components/icons";
import type { SealGrade } from "../../api/sealTypes";
import { cx } from "../../lib/cx";
import { BackToCalculated } from "./BackToCalculated";
import { GradePicker } from "./GradePicker";
import { backText, gradeAt, rowDetail, sectorCoverText, type GradeIndex, type GradeRow, type OwnAsset, type ValidGrade } from "./sealGrades";
import { StateMark } from "./SealIcons";
import { SealLineText } from "./SealLineText";
import { pickerIdOf } from "./sealRowIds";
import { GRADE_MISSING, GRADE_TEXT } from "./sealText";
import { lossText } from "./stabilityStory";
import type { SealFlow } from "./useSealFlow";

/** O que todas as linhas de nota da página recebem igual. */
export type RowShared = {
  index: GradeIndex;
  flow: SealFlow;
  onGrade: (row: GradeRow, grade: SealGrade | null) => void;
  /** A média da bolsa; `null` enquanto a conta não existe (e nos FIIs, que não têm). */
  market: number | null;
  /** Os ativos lidos, para dizer quem fica fora da nota do setor por ter a própria. */
  alone: readonly OwnAsset[];
};

type SealGradeRowProps = RowShared & {
  row: GradeRow;
  /** Há ativo da pessoa nesta linha sem nota nenhuma, e só ela pode dar. */
  missing: boolean;
  open?: ReadonlySet<string>;
  onToggle?: (row: GradeRow) => void;
};

/** Um setor de ações ou um segmento de FII. */
export function SealGradeRow(props: Readonly<SealGradeRowProps>) {
  return props.row.scope === "sector" ? <SectorRow {...props} /> : <FundRow {...props} />;
}

function FundRow({ row, missing, index, flow, onGrade }: Readonly<SealGradeRowProps>) {
  const pickerId = pickerIdOf(row.id);
  const own = gradeAt(index, row.scope, row.key);
  const back = own && <BackToCalculated look="link" text={backText(null, row.scope, false)} pickerId={pickerId} onBack={() => onGrade(row, null)} />;
  return (
    <li className="grade-row">
      <div className="grade-row__main">
        <p className="grade-row__name">{row.name}</p>
        <p className="grade-row__detail">{rowDetail(row, index)}</p>
        <div className="grade-row__picker">
          <GradePicker id={pickerId} name={row.name} value={own} onChange={(grade) => onGrade(row, grade)} />
          <SealLineText line={flow.lines[row.id]} extra={back}>
            {own && <span className="seal-line__part">Sua nota ·</span>}
            {back}
            {!own && missing && <MissingGrade />}
          </SealLineText>
        </div>
      </div>
    </li>
  );
}

/**
 * Um setor de ações: o que vale dentro dele, a nota para o setor inteiro e os
 * segmentos. O segmento com ativo da pessoa está sempre à vista; os outros abrem
 * num botão que diz quantos são.
 */
function SectorRow({ row, open, onToggle, ...shared }: Readonly<SealGradeRowProps>) {
  const { index, flow, onGrade, market, alone } = shared;
  const pickerId = pickerIdOf(row.id);
  const listId = `${pickerId}-segmentos`;
  const isOpen = open?.has(row.id) ?? false;
  const own = gradeAt(index, "sector", row.key);
  const mine = row.segments.filter((segment) => segment.own.length > 0);
  const others = row.segments.filter((segment) => segment.own.length === 0);
  const back = own && <BackToCalculated look="link" text={backText(null, "sector", market !== null)} pickerId={pickerId} onBack={() => onGrade(row, null)} />;
  const list = (segments: readonly GradeRow[]) =>
    segments.map((segment) => <SegmentRow key={segment.id} row={segment} sectorGrade={own} sector={row.key} {...shared} />);
  return (
    <li className={cx("grade-row", isOpen && "is-open")}>
      <div className="grade-row__main">
        <p className="grade-row__name">{row.name}</p>
        <p className="grade-row__detail">{rowDetail(row, index)}</p>
        <p className="grade-row__facts">{sectorCoverText(row, index, alone)}</p>
        <div className="grade-row__picker">
          <p className="grade-row__reach" aria-hidden="true">
            Nota para o setor inteiro
          </p>
          <GradePicker id={pickerId} name={row.name} value={own} onChange={(grade) => onGrade(row, grade)} />
          <SealLineText line={flow.lines[row.id]} extra={back}>
            {back}
          </SealLineText>
        </div>
      </div>
      {mine.length > 0 && <ul className="grade-row__segments">{list(mine)}</ul>}
      {others.length > 0 && onToggle && (
        <button type="button" className="link-btn grade-row__toggle" aria-expanded={isOpen} aria-controls={isOpen ? listId : undefined} onClick={() => onToggle(row)}>
          {toggleText(others.length, mine.length > 0, isOpen)}
          <span className="sr-only"> de {row.name}</span>
          <IconChevronDown width={16} height={16} className="grade-row__chevron" />
        </button>
      )}
      {isOpen && (
        <ul id={listId} className="grade-row__segments grade-row__segments--opened">
          {list(others)}
        </ul>
      )}
    </li>
  );
}

/** "Ver os outros 4 segmentos", "Ver os 9 segmentos", "Esconder os outros 4". */
function toggleText(count: number, besides: boolean, isOpen: boolean): string {
  const verb = isOpen ? "Esconder" : "Ver";
  if (count === 1) return besides ? `${verb} o outro segmento` : `${verb} o segmento`;
  if (besides) return isOpen ? `${verb} os outros ${count}` : `${verb} os outros ${count} segmentos`;
  return `${verb} os ${count} segmentos`;
}

/** O mesmo sinal do critério sem nota na página do ativo: o círculo aberto e a mesma frase. */
function MissingGrade() {
  return (
    <span className="seal-line__part seal-line__part--missing">
      <StateMark state="missing" size={14} />
      {GRADE_MISSING}
    </span>
  );
}

type SegmentRowProps = RowShared & { row: GradeRow; sector: string; sectorGrade: SealGrade | null };

/** Um segmento dentro do setor: vale a nota própria, a do setor ou, sem nenhuma da pessoa, a calculada (tracejadas as duas). */
function SegmentRow({ row, sector, sectorGrade, index, flow, onGrade, market }: Readonly<SegmentRowProps>) {
  const pickerId = pickerIdOf(row.id);
  const own = gradeAt(index, "segment", row.key);
  const { calculated } = row;
  const from = inheritedBy(sector, sectorGrade, row);
  const rest = from && inheritedLine(from, row);
  const back = own && <BackToCalculated look="link" text={backText(from, "segment", calculated !== null)} pickerId={pickerId} onBack={() => onGrade(row, null)} />;
  return (
    <li className="grade-row__main grade-row__main--segment">
      <p className="grade-row__name">{row.name}</p>
      <p className="grade-row__detail">{rowDetail(row, index)}</p>
      {calculated && market !== null && <p className="grade-row__facts">{lossText(calculated.loss_percent, market)} dos anos com prejuízo da operação</p>}
      <div className="grade-row__picker">
        <GradePicker id={pickerId} name={row.name} value={own} inherited={!own && from && rest ? { grade: from.grade, text: rest } : null} onChange={(grade) => onGrade(row, grade)} />
        <SealLineText line={flow.lines[row.id]} extra={back}>
          {own && <span className="seal-line__part">Sua nota{calculated && ` · calculada: ${GRADE_TEXT[calculated.grade]}`} ·</span>}
          {back}
          {!own && (
            <span className="seal-line__part" aria-hidden={rest ? true : undefined}>
              {rest ?? "Ainda não lida"}
            </span>
          )}
        </SealLineText>
      </div>
    </li>
  );
}

function inheritedBy(sector: string, sectorGrade: SealGrade | null, { calculated }: GradeRow): ValidGrade | null {
  if (sectorGrade) return { scope: "sector", key: sector, grade: sectorGrade };
  return calculated ? { scope: "calculated", grade: calculated.grade } : null;
}

/** "Calculada: Estável" ou "Igual ao setor · calculada: Instável". */
function inheritedLine(from: ValidGrade, { calculated }: GradeRow): string {
  if (from.scope === "calculated") return `Calculada: ${GRADE_TEXT[from.grade]}`;
  return calculated ? `Igual ao setor · calculada: ${GRADE_TEXT[calculated.grade]}` : `Igual ao setor: ${GRADE_TEXT[from.grade]}`;
}
