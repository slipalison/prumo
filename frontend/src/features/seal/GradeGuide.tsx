import { useId } from "react";
import { SEAL_GRADES, type SealGrade } from "../../api/sealTypes";
import { cx } from "../../lib/cx";
import { GradeMark } from "./SealIcons";
import { gradeNoteId } from "./sealRowIds";
import { GRADE_ANSWERS, GRADE_ANSWERS_TITLE, GRADE_KEY, GRADE_MEANING, GRADE_OPINION, GRADE_QUESTIONS, GRADE_QUESTIONS_TITLE, GRADE_TEXT } from "./sealText";
import "./seal.css";

type GradeGuideProps = {
  /**
   * `full` (Ajustes): perguntas, notas, significado e a linha de opinião.
   * `short` (seção do ativo): perguntas e notas; o significado fica para o
   * leitor de tela e no ⓘ do critério.
   */
  density: "full" | "short";
};

/**
 * As três perguntas que ajudam a escolher a nota de segmento e o que cada nota
 * quer dizer, sempre à vista onde a nota se dá. É texto, não controle: sem caixa
 * de marcar nem contador, porque um controle prometeria que o Prumo calcula. A
 * linha de cada nota é também a descrição da pílula dela (`gradeNoteId`), e por
 * isso há um guia só por tela.
 */
export function GradeGuide({ density }: Readonly<GradeGuideProps>) {
  const titleId = useId();
  const short = density === "short";
  // Na seção do ativo o nome do critério não é título; o do guia, dentro dele, também não.
  const Title = short ? "p" : "h3";
  return (
    <div className={cx("grade-guide", short && "grade-guide--short")}>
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
      <div className="grade-guide__block">
        {!short && <h3 className="grade-guide__title">{GRADE_ANSWERS_TITLE}</h3>}
        <dl className="grade-meanings">
          {SEAL_GRADES.map((grade) => (
            <div key={grade} className="grade-meanings__item">
              <dt>
                <GradeMark grade={grade} />
                {GRADE_TEXT[grade]}
              </dt>
              <GradeLine grade={grade} short={short} />
            </div>
          ))}
        </dl>
      </div>
      {!short && <p className="grade-guide__opinion">{GRADE_OPINION}</p>}
    </div>
  );
}

/**
 * A linha de uma nota: a resposta e o significado. No curto só a resposta está à
 * vista, e a linha inteira vai num texto só para o leitor de tela: partida em
 * dois, a descrição da pílula sairia com um espaço antes dos dois-pontos.
 */
function GradeLine({ grade, short }: Readonly<{ grade: SealGrade; short: boolean }>) {
  const answer = GRADE_ANSWERS[grade];
  const meaning = GRADE_MEANING[grade];
  if (short) {
    return (
      <dd>
        <span aria-hidden="true">{answer}</span>
        <span id={gradeNoteId(grade)} className="sr-only">
          {answer}: {meaning}
        </span>
      </dd>
    );
  }
  return (
    <dd id={gradeNoteId(grade)}>
      {answer}: <span className="grade-meanings__what">{meaning}</span>
    </dd>
  );
}

/**
 * As mesmas perguntas no ⓘ dos painéis de notas, para quem já rolou para longe
 * do guia. Só `span`: o balão é um `<output>`, e lista não cabe dentro dele.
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
