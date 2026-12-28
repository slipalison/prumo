import { useEffect } from "react";
import { useAssetAnswers } from "../../api/answers";
import type { AnswersTarget, UsAnswersClass } from "../../api/answersTypes";
import type { CriteriaMarket } from "../../api/basketTypes";
import { errorMessage } from "../../api/client";
import { Panel } from "../../components/Layout";
import { Skeleton } from "../../components/Skeleton";
import { jumpTo } from "../../lib/jumpTo";
import { hashQuery } from "../../lib/route";
import { isReturning } from "../../lib/historyEntry";
import { PortfolioAnswers, StudyAnswers } from "../answers/StudyAnswers";
import { CRITERIA_NAME, SECTION_ID } from "./criteriaStory";
import "./criteriaScale.css";

/*
 * A seção "Seus critérios" da Página do ativo, B3 e EUA (designer.md § 2;
 * telas-f2-h § 4): logo depois da faixa de números, com a âncora onde
 * "Estudar" chega. Fora da carteira, o questionário inteiro, respondível no
 * toque, com o rastro de cada resposta, o histórico e o Desfazer; na carteira,
 * o resumo, o caminho para a aba Nota (a resposta que muda o aporte se dá lá),
 * o lote do assistente e o histórico com Desfazer.
 */

/** Chegando por "Estudar" (`?secao=seus-criterios`), a seção vem para a tela e recebe o foco. */
function useArrival(ready: boolean) {
  useEffect(() => {
    if (!ready || isReturning() || hashQuery(window.location.hash).get("secao") !== SECTION_ID) return;
    jumpTo(SECTION_ID);
  }, [ready]);
}

type SectionProps = {
  symbol: string;
  market: CriteriaMarket;
  /** Nos EUA, a classe que a página já sabe: escolhe o questionário de empresa ou o de REIT. */
  usClass?: UsAnswersClass;
  /** O cadastro de sempre (o mesmo do link do cabeçalho). */
  onAdd: () => void;
};

/** A seção, com o esqueleto, o erro com "Tentar de novo" e os dois estados (fora e na carteira). */
export function CriteriaSection({ symbol, market, usClass, onAdd }: Readonly<SectionProps>) {
  const target: AnswersTarget = { symbol, market, usClass };
  const query = useAssetAnswers(target);
  const data = query.data;
  useArrival(data !== undefined);
  return (
    <Panel id={SECTION_ID} tabIndex={-1} title={CRITERIA_NAME} className="criteria-section">
      {query.isPending && <Skeleton height={180} />}
      {query.isError && (
        <div className="criteria-section__error">
          <p className="form-error" role="alert">
            Não consegui ler os seus critérios para este ativo agora. {errorMessage(query.error)}
          </p>
          <button type="button" className="link-btn" onClick={() => void query.refetch()}>
            Tentar de novo
          </button>
        </div>
      )}
      {data?.in_portfolio === true && <PortfolioAnswers data={data} target={target} />}
      {data?.in_portfolio === false && <StudyAnswers data={data} target={target} onAdd={onAdd} />}
    </Panel>
  );
}
