import { Grid } from "../../components/Layout";
import { AssetsPanel } from "./AssetsPanel";
import { RiskPage } from "./RiskPage";
import { PointedAssetProvider } from "./PointedAssetProvider";
import { HIGHLIGHTS, RiskReturnPanel } from "./RiskReturnPanel";
import { SharesPanel } from "./SharesPanel";
import { sourcesAnswer, topShares } from "./riskStory";

/**
 * Risco: de onde vem (`#/desempenho/risco-de-onde-vem`), a terceira das três
 * páginas. Primeiro a resposta (as maiores partes do risco contra o peso de
 * cada uma), ao lado o risco × retorno de todos os ativos e, embaixo, a tabela
 * inteira. Mesma janela das outras duas.
 */
export function RiskSourcesScreen() {
  return (
    <RiskPage
      title="De onde vem o risco da carteira?"
      info={
        <>
          Quanto da oscilação da carteira de hoje vem de cada ativo, e quanto cada um oscilou e rendeu na janela. A parte do
          risco usa os pesos de hoje na janela inteira (peso × o quanto o ativo anda com a carteira, dividido pela oscilação
          dela); renda fixa por valor e ativo sem histórico na janela inteira entram como se não oscilassem. É retrato do
          passado: não é previsão nem recomendação.
        </>
      }
      infoLabel="Sobre a página Risco: de onde vem"
      renderAnswer={(risk) => sourcesAnswer(risk, topShares(risk.assets, HIGHLIGHTS))}
    >
      {(risk) => {
        const top = topShares(risk.assets, HIGHLIGHTS);
        return (
          <PointedAssetProvider>
            {/* A resposta primeiro (no celular ela vem antes do gráfico); o gráfico divide a linha com ela. Apontar um
                ativo numa das três (barra, bolha, linha da tabela) acende o mesmo ativo nas outras. */}
            <Grid cols="aside-main">
              <SharesPanel risk={risk} top={top} />
              <RiskReturnPanel risk={risk} top={top} />
            </Grid>
            <AssetsPanel risk={risk} />
          </PointedAssetProvider>
        );
      }}
    </RiskPage>
  );
}
