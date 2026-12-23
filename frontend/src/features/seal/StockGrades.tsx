import { useRef } from "react";
import type { Seal, SealGrade, SealGradeEntry } from "../../api/sealTypes";
import { InfoTip } from "../../components/InfoTip";
import { Panel } from "../../components/Layout";
import { Segmented } from "../../components/Segmented";
import { GradeQuestionsTip } from "./GradeGuide";
import { GradeRows, type GradeRowsProps } from "./GradeRows";
import { stockGrades, stockGradesText } from "./sealGrades";
import { SealLineText } from "./SealLineText";
import { GRADE_QUESTIONS_TITLE } from "./sealText";
import { SegmentCompare } from "./SegmentCompare";
import type { StockView } from "./stockView";
import type { SealFlow } from "./useSealFlow";
import "./sealSettings.css";

const VIEW_OPTIONS: ReadonlyArray<{ id: StockView; label: string }> = [
  { id: "sectors", label: "Por setor" },
  { id: "compare", label: "Comparar segmentos" },
];

/** A linha onde aparece o resultado do "Voltar todas". */
const ALL_STOCKS_ROW = "grades:stocks";

type StockGradesProps = Omit<GradeRowsProps, "others"> & {
  id: string;
  grades: readonly SealGradeEntry[];
  seals: Readonly<Record<string, Seal>>;
  view: StockView;
  onView: (view: StockView) => void;
};

/**
 * As ações, em duas visões: por setor, para dar uma nota que vale para muitas
 * empresas, e os segmentos lado a lado, para ver onde a operação dá prejuízo com
 * mais frequência.
 */
export function StockGrades({ id, grades, seals, view, onView, ...rows }: Readonly<StockGradesProps>) {
  const { market, index, flow } = rows;
  return (
    <Panel
      id={id}
      tabIndex={-1}
      title="Ações, por setor e segmento"
      infoLabel={GRADE_QUESTIONS_TITLE}
      info={<GradeQuestionsTip />}
      subtitle="A nota é do segmento. A de cada empresa pode ficar um degrau acima ou abaixo, pelo histórico dela. A sua, de setor ou de segmento, vale igual para todas."
      className="seal-settings__grades"
      actions={<Segmented label="Como ver as ações" options={VIEW_OPTIONS} value={view} onChange={onView} />}
    >
      {market !== null && <BackAll grades={stockGrades(grades, seals)} flow={flow} />}
      {view === "sectors" ? (
        <GradeRows {...rows} others="Os outros setores" />
      ) : (
        <SegmentCompare sectors={rows.rows} market={market} index={index} flow={flow} onGrade={rows.onGrade} />
      )}
    </Panel>
  );
}

const ALL_TIP =
  "Tira as suas notas de setor, de segmento e de ativo das ações. Ficam as dos FIIs e as das empresas sem classificação, que não têm calculada.";

/**
 * Tira de uma vez as notas da pessoa em ações. Quem tinha dado nota a todos os
 * setores antes de a calculada existir abre a página com todas elas cobertas:
 * sem este botão, ver a novidade custaria um toque por setor.
 */
function BackAll({ grades, flow }: Readonly<{ grades: readonly SealGradeEntry[]; flow: SealFlow }>) {
  const box = useRef<HTMLDivElement>(null);
  const line = flow.lines[ALL_STOCKS_ROW];
  if (grades.length === 0 && !line) return null;
  const back = () => {
    // O botão some com o toque: o foco fica na linha, onde está o Desfazer.
    box.current?.querySelector<HTMLElement>(".seal-line")?.focus({ preventScroll: true });
    const to = (grade: (entry: SealGradeEntry) => SealGrade | null) => ({ grades: grades.map((entry) => ({ scope: entry.scope, key: entry.key, grade: grade(entry) })) });
    flow.save({
      row: ALL_STOCKS_ROW,
      patch: to(() => null),
      undo: to((entry) => entry.grade),
      before: "",
      kept: "As suas notas continuam valendo.",
      announce: (undone) => (undone ? "Desfeito. As suas notas em ações voltaram." : "As ações voltaram às calculadas."),
    });
  };
  return (
    <div ref={box} className="back-all">
      {grades.length > 0 && (
        <>
          <p className="back-all__text">{stockGradesText(grades)}</p>
          <span className="back-all__action">
            <button type="button" className="grade-back" onClick={back}>
              Voltar todas as ações às calculadas
            </button>
            <InfoTip label="O que voltar às calculadas faz" align="end">
              {ALL_TIP}
            </InfoTip>
          </span>
        </>
      )}
      <SealLineText line={line} saved="As ações voltaram às calculadas." />
    </div>
  );
}

