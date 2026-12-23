import { useId, type ReactNode } from "react";
import { SEAL_GRADES, type SealGrade } from "../../api/sealTypes";
import { cx } from "../../lib/cx";
import { GradeMark } from "./SealIcons";
import { gradeNoteId } from "./sealRowIds";
import { GRADE_ANSWERS, GRADE_ANSWERS_TITLE, GRADE_KEY, GRADE_MEANING, GRADE_OPINION, GRADE_QUESTIONS, GRADE_QUESTIONS_TITLE, GRADE_TEXT } from "./sealText";
import "./seal.css";

/*
 * As três perguntas que ajudam a pensar na nota de estabilidade e o que cada
 * nota quer dizer. É texto, não controle: sem caixa de marcar nem contador,
 * porque um controle prometeria que o Prumo decide por elas. A linha de cada
 * nota é também a descrição da pílula dela (`gradeNoteId`), e por isso ela
 * aparece uma vez só por tela.
 */

type GradeGuideProps = {
  /**
   * `short` (seção do FII): as perguntas e a resposta de cada nota. `ask` (seção
   * da ação): as perguntas e a chave numa frase, porque a calculada já está
   * respondida ao lado. `questions` (Ajustes, no painel dos FIIs): as perguntas,
   * a chave e o que o Prumo faz com elas; os significados estão no alto da página.
   */
  density: "short" | "ask" | "questions";
};

export function GradeGuide({ density }: Readonly<GradeGuideProps>) {
  const titleId = useId();
  const settings = density === "questions";
  // Na seção do ativo o nome do critério não é título; o do guia, dentro dele, também não.
  const Title = settings ? "h3" : "p";
  return (
    <div className={cx("grade-guide", settings && "grade-guide--settings")}>
      <div className="grade-guide__block">
        <Title id={titleId} className="grade-guide__title">
          {GRADE_QUESTIONS_TITLE}
        </Title>
        <ol className="grade-guide__questions" aria-labelledby={titleId}>
          {GRADE_QUESTIONS.map((question) => (
            <li key={question}>{question}</li>
          ))}
        </ol>
      </div>
      {density === "short" && <GradeAnswers />}
      {density === "ask" && <GradeKeyLine />}
      {settings && (
        <p className="grade-guide__key">
          {GRADE_KEY} {GRADE_OPINION}
        </p>
      )}
    </div>
  );
}

/** As respostas e a nota a que levam numa frase; os significados, só para o leitor de tela (as pílulas apontam para eles). */
function GradeKeyLine() {
  return (
    <p className="grade-guide__key">
      {GRADE_KEY}
      {SEAL_GRADES.map((grade) => (
        <span key={grade} id={gradeNoteId(grade)} className="sr-only">
          {" "}
          {GRADE_ANSWERS[grade]}: {GRADE_MEANING[grade]}.
        </span>
      ))}
    </p>
  );
}

/**
 * A resposta que costuma levar a cada nota. A linha inteira, com o significado,
 * vai num texto só para o leitor de tela: partida em dois, a descrição da pílula
 * sairia com um espaço antes dos dois-pontos.
 */
function GradeAnswers() {
  return (
    <dl className="grade-meanings">
      {SEAL_GRADES.map((grade) => (
        <GradeTerm key={grade} grade={grade}>
          <span aria-hidden="true">{GRADE_ANSWERS[grade]}</span>
          <span id={gradeNoteId(grade)} className="sr-only">
            {GRADE_ANSWERS[grade]}: {GRADE_MEANING[grade]}
          </span>
        </GradeTerm>
      ))}
    </dl>
  );
}

/** O que cada nota quer dizer, por extenso: no alto dos Ajustes, antes de qualquer lista em que se dá a nota. */
export function GradeMeanings() {
  return (
    <div className="grade-guide__block grade-meanings-block">
      <h3 className="grade-guide__title">{GRADE_ANSWERS_TITLE}</h3>
      <dl className="grade-meanings">
        {SEAL_GRADES.map((grade) => (
          <GradeTerm key={grade} grade={grade}>
            <span id={gradeNoteId(grade)} className="grade-meanings__what">
              {GRADE_MEANING[grade]}
            </span>
          </GradeTerm>
        ))}
      </dl>
    </div>
  );
}

function GradeTerm({ grade, children }: Readonly<{ grade: SealGrade; children: ReactNode }>) {
  return (
    <div className="grade-meanings__item">
      <dt>
        <GradeMark grade={grade} />
        {GRADE_TEXT[grade]}
      </dt>
      <dd>{children}</dd>
    </div>
  );
}

/**
 * As mesmas perguntas no ⓘ dos painéis de notas, para quem já rolou para longe
 * delas. Só `span`: o balão é um `<output>`, e lista não cabe dentro dele.
 */
export function GradeQuestionsTip() {
  return (
    <>
      {GRADE_QUESTIONS.map((question, index) => (
        <span key={question} className="grade-tip__question">
          <span className="grade-tip__number">{index + 1}</span> {question}
        </span>
      ))}
      <span className="grade-tip__key">{GRADE_KEY}</span>
    </>
  );
}
