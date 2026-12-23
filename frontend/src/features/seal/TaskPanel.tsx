import type { SealSettings } from "../../api/sealTypes";
import { Panel } from "../../components/Layout";
import { MagneticButton } from "../../components/MagneticButton";
import { GradeMeanings } from "./GradeGuide";
import { coverageText, gradesLeft, taskParts, taskSubtitle, taskSummary, taskTitle, type SegmentTask } from "./sealGrades";
import "./sealSettings.css";

type TaskPanelProps = {
  id: string;
  task: SegmentTask;
  settings: SealSettings;
  /** Leva à primeira linha sem nota. */
  onGo: () => void;
  /** Os ativos da pessoa não chegaram: tenta de novo. */
  onRetry: (() => void) | null;
};

/**
 * O tamanho do que falta e o que cada nota quer dizer, antes das listas em que
 * se dá a nota. O botão principal só existe quando há o que só a pessoa pode
 * fazer; sem falta, a página não tem nenhum.
 */
export function TaskPanel({ id, task, settings, onGo, onRetry }: Readonly<TaskPanelProps>) {
  const left = gradesLeft(task);
  return (
    <Panel id={id} tabIndex={-1} title={onRetry ? "As notas de estabilidade" : taskTitle(task)} className="seal-task">
      <div className="seal-task__cols">
        <div className="seal-task__status">
          {onRetry ? (
            <p className="seal-task__subtitle">
              Não deu para carregar os seus ativos. As notas de setor e segmento estão embaixo.{" "}
              <button type="button" className="link-btn seal-line__action" onClick={onRetry}>
                Tentar de novo
              </button>
            </p>
          ) : (
            <>
              <p className="seal-task__subtitle">{taskSubtitle(task)}</p>
              {task.assets > 0 && <TaskBar task={task} />}
              {left > 0 && (
                <MagneticButton magnetic={false} className="seal-task__go" onClick={onGo}>
                  {left === 1 ? "Dar a que falta" : `Dar as ${left} que faltam`}
                </MagneticButton>
              )}
            </>
          )}
          <p className="seal-task__coverage">{coverageText(settings)}</p>
        </div>
        <GradeMeanings />
      </div>
    </Panel>
  );
}

/** De quem são as notas dos ativos da pessoa: uma barra em partes, com o nome de cada uma embaixo, na mesma ordem. */
function TaskBar({ task }: Readonly<{ task: SegmentTask }>) {
  const parts = taskParts(task);
  return (
    <div className="task-bar">
      <p className="sr-only">{taskSummary(task)}</p>
      <div className="task-bar__track chart-grow-x" aria-hidden="true">
        {parts.map(({ owner, count }) => (
          <span key={owner} className="task-bar__part" data-owner={owner} style={{ flexGrow: count }} />
        ))}
      </div>
      <ul className="task-bar__labels" aria-hidden="true">
        {parts.map(({ owner, label }) => (
          <li key={owner} className="task-bar__label">
            <span className="task-bar__swatch task-bar__part" data-owner={owner} />
            {label}
          </li>
        ))}
      </ul>
    </div>
  );
}
