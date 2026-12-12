import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { QuestionnaireProgress } from "../../api/answersTypes";
import { QuestionnaireScoreCell } from "./QuestionnaireCell";
import { listScore, listScoreValue } from "./answersStory";

/** O andamento de um papel fictício: `answered` de `total`, com a nota e o intervalo que o servidor manda. */
function progress(answered: number, total: number, score: number): QuestionnaireProgress {
  const unanswered = total - answered;
  return { answered, total, unanswered, score_so_far: score, full_score_range: { min: score - unanswered, max: score + unanswered }, last_answer: null };
}

describe("a nota do questionário nas listas", () => {
  it("com todas respondidas, a nota completa com o nome dela, como na página do ativo", () => {
    render(<QuestionnaireScoreCell symbol="FICT3" progress={progress(8, 8, 6)} inPortfolio={false} />);
    expect(screen.getByText("nota completa +6")).toBeInTheDocument();
    expect(screen.queryByText(/pode ir/)).not.toBeInTheDocument();
  });

  it("com parte respondida, a nota até agora e até onde ela pode ir", () => {
    render(<QuestionnaireScoreCell symbol="FICT3" progress={progress(5, 8, -1)} inPortfolio={false} />);
    expect(screen.getByText("nota até agora −1")).toBeInTheDocument();
    expect(screen.getByText("pode ir de −4 a +2 com as 3 que faltam")).toBeInTheDocument();
    expect(listScore(progress(7, 8, 0))?.detail).toBe("pode ir de −1 a +1 com a que falta");
  });

  it("sem nenhuma resposta, diz \"sem respostas\" escrito, e não ordena por um zero que não existe", () => {
    render(<QuestionnaireScoreCell symbol="FICT3" progress={progress(0, 8, 0)} inPortfolio={false} />);
    expect(screen.getByText("sem respostas")).toBeInTheDocument();
    expect(screen.queryByText(/\+0|nota/)).not.toBeInTheDocument();
    expect(listScoreValue(progress(0, 8, 0))).toBeNull();
    expect(listScoreValue(progress(3, 8, 0))).toBe(0);
  });

  it("na carteira, o caminho da aba Nota; sem a nota do servidor, \"sem nota\"", () => {
    const { unmount } = render(<QuestionnaireScoreCell symbol="FICT3" progress={null} inPortfolio />);
    expect(screen.getByRole("link", { name: "ver na aba Nota de FICT3" })).toHaveAttribute("href", "#/carteira?ativo=FICT3&aba=nota");
    unmount();
    const old: QuestionnaireProgress = { answered: 2, total: 8, last_answer: null };
    render(<QuestionnaireScoreCell symbol="FICT3" progress={old} inPortfolio={false} />);
    expect(screen.getByText("sem nota")).toBeInTheDocument();
    expect(listScoreValue(old)).toBeNull();
  });
});
