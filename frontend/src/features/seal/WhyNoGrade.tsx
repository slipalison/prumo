import type { NoGrade } from "./sealGrades";
import { FUND_GRADE_NOTE } from "./sealText";
import "./seal.css";

const TEXT: Record<NoGrade, { title: string; text: string }> = {
  fund: { title: "Por que não há nota calculada", text: FUND_GRADE_NOTE },
  unclassified: {
    title: "Por que não há nota calculada",
    text: "A B3 não põe esta empresa em nenhum segmento, e a conta parte do segmento. Vale só a sua nota.",
  },
  waiting: {
    title: "Por que ainda não há nota calculada",
    text: "O Prumo ainda não leu os balanços de todos os anos desde 2010. Sem eles, a conta seria de meia bolsa. A leitura continua sozinha.",
  },
};

/** No lugar da conta, o motivo de não haver uma. */
export function WhyNoGrade({ reason }: Readonly<{ reason: NoGrade }>) {
  const { title, text } = TEXT[reason];
  return (
    <div className="stability-why">
      <p className="stability__title">{title}</p>
      <p className="stability__text">{text}</p>
    </div>
  );
}
