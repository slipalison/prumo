import type { AutoAnswer } from "../../api/autoAnswersTypes";
import type { AssetQuestionnaire, ChecklistQuestion } from "../../api/types";
import { HowToRead } from "../../components/HowToRead";
import { Term } from "../../components/Term";
import { TermText } from "../../components/TermText";
import { useHowToRead } from "../../lib/howToRead";
import { useMoney } from "../../lib/privacy";
import { factValue } from "../autoAnswers/autoAnswersStory";
import { ETF_SCORE_HOW, guaranteesOf, keyFact, readingOf } from "./etfQuestionnaire";
import "../../styles/etf.css";

/**
 * "O que a regra garante": o que vale para todo ETF daquele mercado, fora da
 * nota (não é pergunta, é a regra), com a fonte de cada linha.
 */
export function GuaranteesBand({ q }: Readonly<{ q: AssetQuestionnaire }>) {
  const items = guaranteesOf(q.venue, q.kind);
  return (
    <section className="etf-band" aria-label="O que a regra garante">
      <h4 className="etf-band__title">O que a regra garante</h4>
      <p className="field__hint etf-band__note">Vale para todo {q.venue === "us" ? "ETF dos EUA" : "ETF deste mercado"}: fica fora da nota.</p>
      <ul className="etf-band__list">
        {items.map((item) => (
          <li key={item.text} className="etf-band__item">
            <TermText>{item.text}</TermText>{" "}
            <span className="etf-band__source">
              Fonte:{" "}
              {item.url ? (
                <a href={item.url} target="_blank" rel="noreferrer">
                  {item.source}
                </a>
              ) : (
                item.source
              )}
            </span>
          </li>
        ))}
        <LendingItem q={q} />
      </ul>
    </section>
  );
}

/**
 * Quanto da carteira está emprestado a terceiros: a carteira mensal da CVM no
 * ETF da B3; fora da B3 não há dado aberto.
 */
function LendingItem({ q }: Readonly<{ q: AssetQuestionnaire }>) {
  if (q.lending) {
    const share = q.lending.share.toLocaleString("pt-BR", { style: "percent", maximumFractionDigits: 1 });
    const [year, month] = q.lending.reference.split("-");
    return (
      <li className="etf-band__item">
        Emprestado a terceiros: {share} da carteira em {month}/{year}.{" "}
        <span className="etf-band__source">Fonte: carteira mensal do fundo na CVM (CDA)</span>
      </li>
    );
  }
  const missing =
    q.venue === "b3"
      ? "a carteira do fundo na CVM ainda não está no Prumo (ou tem parte confidencial no mês)"
      : "não há dado aberto para este mercado no Prumo";
  return <li className="etf-band__item etf-band__item--pending">Quanto da carteira está emprestado a terceiros: {missing}.</li>;
}

/**
 * "Onde achar" e "Como ler" de uma pergunta: o seu número (o do dado, quando
 * há), o que a pergunta mede e como ler a resposta.
 */
export function QuestionReading({ question, auto }: Readonly<{ question: ChecklistQuestion; auto: AutoAnswer | undefined }>) {
  const money = useMoney();
  // "O que mede" e "Como ler" somem com as explicações desligadas; o seu número e o onde achar ficam.
  const [shown] = useHowToRead();
  const reading = readingOf(question);
  if (!reading) return null;
  const fact = keyFact(auto);
  return (
    <div className="etf-reading">
      {reading.measures && (
        <dl className="etf-reading__how">
          <div>
            <dt>O seu número</dt>
            <dd>{fact ? `${fact.label}: ${factValue(fact, money)}` : "sem o dado no Prumo: confira em Onde achar"}</dd>
          </div>
          {shown && (
            <>
              <div>
                <dt>O que mede</dt>
                <dd>
                  <TermText>{reading.measures}</TermText>
                </dd>
              </div>
              <div>
                <dt>Como ler</dt>
                <dd>
                  <TermText>{reading.read}</TermText>
                </dd>
              </div>
            </>
          )}
        </dl>
      )}
      <p className="etf-reading__where">
        <span className="etf-reading__label">Onde achar:</span> <TermText>{reading.where}</TermText>
      </p>
    </div>
  );
}

/** O título de uma camada, com o termo explicado. */
export function LayerTitle({ layer }: Readonly<{ layer: "vehicle" | "holdings" }>) {
  return (
    <h4 className="etf-layer__title">
      {layer === "vehicle" ? (
        <>
          O veículo e o custo <span className="etf-layer__hint">(<Term id="taxa-total">taxa total</Term>, tamanho, idade, volume)</span>
        </>
      ) : (
        <>O que ele carrega</>
      )}
    </h4>
  );
}

/** O "Como ler" do questionário de ETF inteiro: o seu número, o que mede e como ler a nota. */
export function EtfScoreHow({ yours }: Readonly<{ yours: string }>) {
  return (
    <section className="etf-how" aria-label="Como ler o questionário">
      <h4 className="etf-layer__title">Como ler</h4>
      <HowToRead yours={yours} measures={ETF_SCORE_HOW.measures} scale={ETF_SCORE_HOW.scale} />
    </section>
  );
}
