import { errorMessage } from "../../api/client";
import { GlassCard } from "../../components/GlassCard";
import { HowToRead, HowToReadToggle } from "../../components/HowToRead";
import { Page, PageHeader } from "../../components/Layout";
import { MagneticButton } from "../../components/MagneticButton";
import { Skeleton } from "../../components/Skeleton";
import { ReferencesCard } from "./ReferencesCard";
import { referencesReading, referencesSummary } from "./referencesStory";
import { useAnalysis } from "./useAnalysis";

/**
 * Análise › Referências de preço (`#/analise/referencias`): o Bazin e o Graham
 * das ações, o VP e o Rendimento dos FIIs e a escolha do teto de cada ativo.
 * Era o fim de uma tela de três alturas; uma função inteira ganha nome na
 * navegação (docs/design.md, "Nada escondido"). A regra do teto não muda: é
 * escolha da pessoa, e a referência é pública, não recomendação.
 */
export function ReferencesScreen() {
  const analysis = useAnalysis();
  const references = analysis.data?.references;

  return (
    <Page className="analysis references-page">
      <PageHeader
        title="Que referências de preço os seus ativos têm?"
        summary={references ? referencesSummary(references) : undefined}
        infoLabel="Sobre as referências de preço"
        info={
          <>
            Preços de referência calculados de fontes públicas (proventos, lucro e patrimônio por ação, valor patrimonial
            dos fundos) e o teto que você escolheu para cada ativo. O teto é seu: um método, um valor próprio ou nenhum.
            Acima dele o ativo fica fora do aporte.
          </>
        }
        actions={<HowToReadToggle />}
      />

      {analysis.isPending && (
        <GlassCard as="section" aria-label="Carregando as referências de preço" className="analysis__loading">
          <Skeleton height={28} width="45%" />
          <Skeleton height={180} />
        </GlassCard>
      )}
      {analysis.isError && (
        <GlassCard as="section" role="alert" className="analysis__error">
          <p>{errorMessage(analysis.error)}</p>
          <MagneticButton variant="ghost" magnetic={false} onClick={() => void analysis.refetch()}>
            Tentar de novo
          </MagneticButton>
        </GlassCard>
      )}
      {references && (
        <ReferencesCard
          references={references}
          reading={
            <HowToRead
              className="references__reading"
              yours={referencesReading(references)}
              measures="Preços calculados por fórmulas públicas: o Bazin parte dos proventos e do rendimento que você quer receber; o Graham, do lucro e do patrimônio por ação; nos FIIs, o valor patrimonial da cota e o rendimento-alvo do tipo de fundo. “Pelas duas” é a menor das duas de cada linha."
              scale="Cada referência é um preço em reais para pôr ao lado do preço de hoje. É referência pública, não recomendação: não diz o que fazer com o ativo. “—” quer dizer que a fórmula não tem como sair (prejuízo, sem proventos), com o motivo."
            />
          }
        />
      )}
    </Page>
  );
}
