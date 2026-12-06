import { useEffect } from "react";
import { useAssetCriteria } from "../../api/basket";
import type { AssetCriteria, CriteriaMarket } from "../../api/basketTypes";
import { errorMessage } from "../../api/client";
import { HowToRead } from "../../components/HowToRead";
import { Panel } from "../../components/Layout";
import { Skeleton } from "../../components/Skeleton";
import { Term } from "../../components/Term";
import { jumpTo } from "../../lib/jumpTo";
import { hashQuery } from "../../lib/route";
import { CriteriaEvidence, OutsideNotice, RulerTicks } from "./CriteriaParts";
import { answeredOf, countsText, CRITERIA_HOW, criteriaHeadline, insideSummary, offClassText, outsideSubline, readingText, SECTION_ID } from "./criteriaStory";

/*
 * A seção "Seus critérios (parte calculável)" da Página do ativo, B3 e EUA
 * (telas-f2-h § 4): logo depois da faixa de números, com a âncora onde
 * "Estudar" chega. Fora da carteira, a evidência aberta e o aviso fixo; na
 * carteira, só o resumo e o caminho para a aba Nota (a evidência vive lá).
 */

const SECTION_TITLE = (
  <>
    Seus critérios (<Term id="parte-calculavel">parte calculável</Term>)
  </>
);

/** Chegando por "Estudar" (`?secao=seus-criterios`), a seção vem para a tela e recebe o foco. */
function useArrival(ready: boolean) {
  useEffect(() => {
    if (!ready || hashQuery(window.location.hash).get("secao") !== SECTION_ID) return;
    jumpTo(SECTION_ID);
  }, [ready]);
}

function Inside({ data }: Readonly<{ data: AssetCriteria }>) {
  return (
    <div className="criteria-section__inside">
      <RulerTicks counts={data} />
      <p>{insideSummary(data)}</p>
      <a className="link-btn" href={`#/carteira?ativo=${encodeURIComponent(data.symbol)}&aba=nota`}>
        Abrir na aba Nota
      </a>
    </div>
  );
}

type OutsideProps = { data: AssetCriteria; onAdd: () => void };

function Outside({ data, onAdd }: Readonly<OutsideProps>) {
  const { answered, rules } = answeredOf(data);
  return (
    <div className="criteria-section__outside">
      {data.off_class && <p className="inline-notice">{offClassText(data.off_class)}</p>}
      <h3 className="criteria-section__headline">{criteriaHeadline(data, data.scale)}</h3>
      {rules > 0 && (
        <div className="criteria-summary">
          <RulerTicks counts={data} />
          <p className="criteria-summary__line">
            {countsText(data)} · {outsideSubline(data)}
          </p>
        </div>
      )}
      {rules === 0 && (
        <a className="link-btn" href="#/ajustes/criterios">
          Ver as perguntas
        </a>
      )}
      <OutsideNotice answered={answered} questions={data.questions} />
      <CriteriaEvidence data={data} />
      <div className="criteria-section__actions">
        <button type="button" className="btn btn--primary" onClick={onAdd}>
          Adicionar à carteira
        </button>
      </div>
      <HowToRead measures={CRITERIA_HOW.measures} scale={CRITERIA_HOW.scale} />
    </div>
  );
}

type SectionProps = {
  symbol: string;
  market: CriteriaMarket;
  /** O cadastro de sempre (o mesmo do link do cabeçalho). */
  onAdd: () => void;
};

/** A seção, com o esqueleto, o erro com "Tentar de novo" e os dois estados (fora e na carteira). */
export function CriteriaSection({ symbol, market, onAdd }: Readonly<SectionProps>) {
  const query = useAssetCriteria(symbol, market);
  const data = query.data;
  useArrival(data !== undefined);
  const reading = data?.items.length === 0 ? readingText(data.reading, market) : null;
  return (
    <Panel id={SECTION_ID} tabIndex={-1} title={SECTION_TITLE} className="criteria-section">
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
      {reading && <p className="criteria-evidence__reading">{reading}</p>}
      {data && !reading && (data.in_portfolio ? <Inside data={data} /> : <Outside data={data} onAdd={onAdd} />)}
    </Panel>
  );
}
