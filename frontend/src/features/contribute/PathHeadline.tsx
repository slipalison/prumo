import type { Objective } from "../../api/objectivesTypes";
import { useMoney } from "../../lib/privacy";
import { pathHeadlineStory, type HeadlineFigure, type PathHeadlineSource } from "./headline";

type PathHeadlineProps = {
  /** O destaque do caminho do seletor (`headline` da entrada do `GET /strategies`, com o motivo dela); sem ele, nada aparece. */
  headline?: PathHeadlineSource | null;
  /** O objetivo do aporte; sem objetivo, nada aparece. */
  objective: Objective | null;
};

function Figure({ figure }: Readonly<{ figure: HeadlineFigure }>) {
  return (
    <div className="path-headline__item">
      <dt className="path-headline__label">{figure.label}</dt>
      <dd className="path-headline__figure">{figure.figure}</dd>
      {figure.notes.map((note) => (
        <dd key={note} className="path-headline__note">
          {note}
        </dd>
      ))}
    </div>
  );
}

/**
 * Valor e Tempo do caminho escolhido, logo abaixo do seletor do Aportar: quanto
 * falta investir e quando chega (na renda, pelo recebido), com o aporte para o
 * prazo menor, embaixo. A região é viva: trocar o caminho lê os números novos.
 */
export function PathHeadline({ headline, objective }: Readonly<PathHeadlineProps>) {
  const money = useMoney();
  if (!headline || !objective) return null;
  const story = pathHeadlineStory(headline, objective, money);
  return (
    <div className="path-headline" aria-live="polite">
      <p className="path-headline__lead">{story.lead}</p>
      <dl className="path-headline__pair">
        <Figure figure={story.value} />
        <Figure figure={story.time} />
      </dl>
      {story.deadline && <p className="path-headline__deadline">{story.deadline}</p>}
      {story.same && <p className="path-headline__same">{story.same}</p>}
    </div>
  );
}
