import { useDiversification } from "../../api/risk";
import type { Risk } from "../../api/riskTypes";
import { CorrelationPanel } from "./CorrelationPanel";
import { DiversificationRow } from "./DiversificationPanels";
import { PAIRS, PairsPanel } from "./PairsPanel";
import { RiskPage } from "./RiskPage";
import { namedPair, strongestPairs, togetherAnswer } from "./riskStory";
import { TermIn } from "./TermIn";

/**
 * Risco: o que anda junto (`#/desempenho/risco-anda-junto`), a segunda das
 * três páginas. Do geral ao particular: a correlação média dos pares (a
 * resposta), os pares que mais andam juntos, os que andam em sentido oposto e,
 * embaixo, a matriz inteira para consulta. Mesma janela das outras duas.
 */
export function RiskTogetherScreen() {
  // A média por janela vem de outra consulta, pedida aqui uma vez só: a resposta do topo e os dois painéis dela usam
  // a mesma. Enquanto não chega, a resposta diz só o par.
  const diversification = useDiversification();
  return (
    <RiskPage
      title="Seus ativos sobem e caem juntos?"
      info={
        <>
          Quanto os ativos da carteira subiram e caíram nos mesmos pregões da janela: a correlação de cada par, de −1 (um sobe
          quando o outro cai) a 1 (sobem e caem juntos), com os retornos diários em reais e os proventos dentro. É retrato do
          passado: não é previsão nem recomendação.
        </>
      }
      infoLabel="Sobre a página Risco: o que anda junto"
      renderAnswer={(risk) => {
        const average = diversification.data?.windows.find((w) => w.window === risk.window)?.average ?? null;
        const answer = togetherAnswer(average, namedPair(risk.assets, strongest(risk)[0]), risk.window);
        return answer === null ? null : <TermIn text={answer} word="correlação" />;
      }}
    >
      {(risk) => {
        const pairs = strongest(risk);
        return (
          <>
            <DiversificationRow query={diversification} selected={risk.window}>
              <PairsPanel risk={risk} pairs={pairs} />
            </DiversificationRow>
            <CorrelationPanel risk={risk} pairs={pairs} />
          </>
        );
      }}
    </RiskPage>
  );
}

/** Os pares que mais andam juntos: os mesmos na lista e no contorno da matriz. */
function strongest(risk: Risk) {
  return strongestPairs(risk.correlation.asset_ids, risk.correlation.values, PAIRS);
}
