import type { QuestionnaireProgress } from "../../api/answersTypes";
import { studyHref } from "../market/criteriaStory";
import { IN_PORTFOLIO_PROGRESS, progressDetail, progressMain } from "./answersStory";
import "./answers.css";

/*
 * A coluna "Questionário" de Seguidos e da lista de estudo (designer.md D2.13;
 * design-engineer.md § 6.5): "12 de 20" com uma barrinha neutra (progresso de
 * estudo não é dinheiro) e, embaixo, a última resposta. O número leva à seção
 * da Página do ativo, onde se responde; na carteira, à aba Nota.
 */

type CellProps = {
  symbol: string;
  progress: QuestionnaireProgress | null | undefined;
  inPortfolio: boolean;
};

export function QuestionnaireCell({ symbol, progress, inPortfolio }: Readonly<CellProps>) {
  if (inPortfolio) {
    return (
      <a className="q-cell__detail q-cell__link" href={`#/carteira?ativo=${encodeURIComponent(symbol)}&aba=nota`}>
        {IN_PORTFOLIO_PROGRESS}
        <span className="sr-only"> de {symbol}</span>
      </a>
    );
  }
  if (!progress) return <span className="q-cell__detail">—</span>;
  const share = progress.total > 0 ? progress.answered / progress.total : 0;
  return (
    <span className="q-cell">
      <a className="q-cell__main q-cell__link" href={studyHref(symbol)}>
        <span className="q-cell__bar" aria-hidden="true">
          <span className="q-cell__fill" style={{ ["--share" as string]: share }} />
        </span>
        {progressMain(progress)}
        <span className="sr-only"> perguntas respondidas de {symbol}</span>
      </a>
      <span className="q-cell__detail">{progressDetail(progress)}</span>
    </span>
  );
}
