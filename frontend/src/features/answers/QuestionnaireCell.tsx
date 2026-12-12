import type { QuestionnaireProgress } from "../../api/answersTypes";
import { studyHref } from "../market/criteriaStory";
import { IN_PORTFOLIO_PROGRESS, IN_PORTFOLIO_SCORE, listScore, progressDetail, progressMain } from "./answersStory";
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

/** A aba Nota do papel na Carteira, onde ele é respondido quando está nela. */
function portfolioNoteHref(symbol: string): string {
  return `#/carteira?ativo=${encodeURIComponent(symbol)}&aba=nota`;
}

export function QuestionnaireCell({ symbol, progress, inPortfolio }: Readonly<CellProps>) {
  if (inPortfolio) {
    return (
      <a className="q-cell__detail q-cell__link" href={portfolioNoteHref(symbol)}>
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

/**
 * A coluna "Nota" de Seguidos e da lista de estudo: a nota do questionário
 * com o nome dela, as mesmas palavras e o mesmo número da página do ativo
 * ("nota completa +6"; "nota até agora +6" e até onde pode ir), "sem
 * respostas" escrito, nunca só a cor nem o traço. Na carteira, a nota mora
 * na aba Nota.
 */
export function QuestionnaireScoreCell({ symbol, progress, inPortfolio }: Readonly<CellProps>) {
  if (inPortfolio) {
    return (
      <a className="q-cell__detail q-cell__link" href={portfolioNoteHref(symbol)}>
        {IN_PORTFOLIO_SCORE}
        <span className="sr-only"> de {symbol}</span>
      </a>
    );
  }
  const score = progress ? listScore(progress) : null;
  if (!score) return <span className="q-cell__detail">sem nota</span>;
  return (
    <span className="q-cell">
      <span className="q-cell__main">{score.main}</span>
      {score.detail && <span className="q-cell__detail q-cell__range">{score.detail}</span>}
    </span>
  );
}
