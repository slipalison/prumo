import type { AutoAnswer, AutoChange } from "../../api/autoAnswersTypes";
import type { ChecklistQuestion } from "../../api/types";
import { AnswerToggle } from "../../components/AnswerToggle";
import { TermText } from "../../components/TermText";
import { useMoney } from "../../lib/privacy";
import type { Answer } from "../../lib/score";
import { answerWord, blankLine, changeLine, evidenceDetail, evidenceHeadline } from "./autoAnswersStory";
import "../../styles/autoAnswers.css";

type ChecklistAnswerProps = {
  question: ChecklistQuestion;
  /** A resposta da pessoa no rascunho da folha (`null` = em branco). */
  value: Answer;
  /** A resposta automática da pergunta, quando ela tem regra. */
  auto: AutoAnswer | undefined;
  /** As mudanças da automática desta pergunta, da mais nova para a mais velha. */
  changes: readonly AutoChange[];
  onChange: (value: Answer) => void;
  /** As siglas já marcadas no checklist (uma marca por bloco). */
  seen: Set<string>;
  /** A resposta salva veio do assistente: a etiqueta "via MCP · Claude" enquanto ela não mudar no rascunho. */
  origin?: { answer: boolean; label: string };
};

/**
 * Uma pergunta do checklist com o estado da resposta
 * (docs/respostas-automaticas.md):
 *
 * - **Sua resposta**: as pílulas, como sempre. Se o dado diz outra coisa, a
 *   linha "Pelo dado: Não — …" e "Usar o dado" (apaga a sua no rascunho; ao
 *   salvar, a automática passa a valer e a acompanhar o dado).
 * - **Automática**: o selo, a pílula do dado tracejada e de onde ele veio.
 *   Tocar numa pílula responde à mão (vira sua).
 * - **Sem resposta**: o motivo; quando o Prumo não tem como saber, diz que só
 *   a pessoa responde.
 */
export function ChecklistAnswer({ question, value, auto, changes, onChange, seen, origin }: Readonly<ChecklistAnswerProps>) {
  const money = useMoney();
  const data = auto?.answer ?? null;
  const mine = typeof value === "boolean";

  if (mine) {
    const diverges = data !== null && data !== value;
    const viaAssistant = origin?.answer === value ? origin.label : null;
    return (
      <AnswerToggle
        questionId={question.id}
        prompt={question.prompt}
        value={value}
        onChange={onChange}
        seen={seen}
        tag={viaAssistant ? <span className="auto-answer__tag">{viaAssistant}</span> : undefined}
      >
        {diverges && auto && (
          <p className="auto-answer__line auto-answer__line--diverges">
            <span>
              Pelo dado: <strong>{answerWord(data)}</strong> — <TermText seen={seen}>{evidenceHeadline(auto.evidence, money)}</TermText>
            </span>
            <button type="button" className="link-btn auto-answer__use" onClick={() => onChange(null)}>
              Usar o dado
            </button>
          </p>
        )}
      </AnswerToggle>
    );
  }

  if (data !== null && auto) {
    const latest = changes[0];
    return (
      <AnswerToggle
        questionId={question.id}
        prompt={question.prompt}
        value={data}
        automatic
        // Tocar na pílula marcada pelo dado confirma a mesma resposta à mão.
        onChange={(next) => onChange(next ?? data)}
        seen={seen}
        tag={<span className="auto-answer__tag">Automática</span>}
      >
        <p className="auto-answer__line">
          <TermText seen={seen}>{evidenceDetail(auto.evidence, money)}</TermText>
        </p>
        {latest && (
          <p className="auto-answer__line auto-answer__line--change">
            <TermText seen={seen}>{changeLine(latest, money)}</TermText>
          </p>
        )}
      </AnswerToggle>
    );
  }

  return (
    <AnswerToggle questionId={question.id} prompt={question.prompt} value={null} onChange={onChange} seen={seen}>
      <p className="auto-answer__line auto-answer__line--blank">
        <TermText seen={seen}>{blankLine(auto ? auto.evidence : null)}</TermText>
      </p>
      {auto && changes[0] && (
        <p className="auto-answer__line auto-answer__line--change">
          <TermText seen={seen}>{changeLine(changes[0], money)}</TermText>
        </p>
      )}
    </AnswerToggle>
  );
}
