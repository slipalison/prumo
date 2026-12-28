import type { Portfolio } from "../../api/types";
import { Grid, Page, PageHeader } from "../../components/Layout";
import { useAddressJump } from "../../lib/useAddressJump";
import { CompositionPanel } from "./CompositionPanel";
import { ConcentrationPanel } from "./ConcentrationPanel";
import { GoalHistoryPanel } from "./GoalHistoryPanel";
import { POSITIONS_RESULT_ID } from "./compositionLinks";
import { classOrder, compositionAnswer } from "./portfolioStory";
import { PositionsResultPanel } from "./PositionsResultPanel";
import { SectorBreakdown } from "./SectorBreakdown";

/** A resposta do topo: a frase da composição, ou o que fazer sem posição nenhuma. */
function CompositionAnswer({ portfolio }: Readonly<{ portfolio: Portfolio }>) {
  const answer = compositionAnswer(portfolio.assets.map((a) => ({ assetClass: a.asset_class, value: a.current_value })));
  if (answer) return <>{answer}.</>;
  return (
    <>
      Sem ativo com valor ainda: <a href="#/carteira">cadastre em Posições</a> para ver do que a carteira é feita.
    </>
  );
}

/** A seção que um link de fora pede (o "Lucro total" do Início). */
const sectionId = (wanted: string) => (wanted === POSITIONS_RESULT_ID ? POSITIONS_RESULT_ID : null);

/**
 * Carteira › Composição: do que a carteira é feita, do todo ao detalhe — o
 * diagrama da composição (aberto, decisão do dono), os setores de cada classe,
 * a concentração em poucos nomes, quem está no lucro e no prejuízo e, por fim,
 * a distância da meta ao longo do tempo. Tudo aberto; as outras formas de ver
 * cada dado ficam no seletor de cada painel. Saiu de Posições para cada página
 * responder uma pergunta (Posições: "está na meta?").
 */
export function CompositionScreen({ portfolio }: Readonly<{ portfolio: Portfolio }>) {
  useAddressJump("secao", sectionId);
  const withAssets = classOrder(portfolio.classes).filter((c) => c.asset_count > 0);

  return (
    <Page className="portfolio composition-page">
      <PageHeader
        title="Do que a carteira é feita?"
        summary={<CompositionAnswer portfolio={portfolio} />}
        infoLabel="Sobre a Composição"
        info="O retrato de hoje, do todo ao detalhe: as classes, os setores e os ativos no diagrama; os setores de cada classe; quanto a carteira depende de poucos nomes; quem está no lucro e no prejuízo; e como a distância da meta andou mês a mês. Informa, não recomenda alocação."
      />

      <CompositionPanel assets={portfolio.assets} />

      <Grid cols="auto" minWidth="320px" alignStart className="composition-page__sectors">
        {withAssets.map((c) => (
          <SectorBreakdown
            key={c.asset_class}
            assetClass={c.asset_class}
            assets={portfolio.assets.filter((a) => a.asset_class === c.asset_class)}
          />
        ))}
      </Grid>

      <Grid cols={2} alignStart>
        <ConcentrationPanel assets={portfolio.assets} />
        <PositionsResultPanel assets={portfolio.assets} />
      </Grid>

      <GoalHistoryPanel />
    </Page>
  );
}
