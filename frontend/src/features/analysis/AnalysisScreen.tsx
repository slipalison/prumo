import { errorMessage } from "../../api/client";
import type { Analysis } from "../../api/analysisTypes";
import { Disclosure } from "../../components/Disclosure";
import { GlassCard } from "../../components/GlassCard";
import { HowToRead, HowToReadToggle } from "../../components/HowToRead";
import { Grid, Page, PageHeader } from "../../components/Layout";
import { MagneticButton } from "../../components/MagneticButton";
import { Plumb } from "../../components/Plumb";
import { Skeleton } from "../../components/Skeleton";
import { CLASS_META } from "../../lib/assetClasses";
import { attentionText } from "../../lib/analysisText";
import { formatRelative, plural } from "../../lib/format";
import { AttentionCard } from "./AttentionCard";
import { DimensionCard } from "./DimensionCard";
import { DimensionScores } from "./DimensionScores";
import { HighlightsCard } from "./HighlightsCard";
import { ProfileCard } from "./ProfileCard";
import { analysisAnswer, scoresReading } from "./analysisStory";
import { useAnalysis } from "./useAnalysis";
import { useIsAllScope } from "../../app/portfolioScope";

/**
 * Análise da carteira: o que olhar além da meta por classe. Quatro dimensões
 * (diversificação, dividendos, rentabilidade e qualidade), cada uma pontuada
 * pelo percentual de regras ligadas, com dado, que estão ok. As regras e os
 * limites são seus, em Ajustes. Nada aqui manda comprar ou vender.
 *
 * O título é a pergunta ("A carteira está dentro das suas regras?") e o
 * `summary`, a resposta (`analysisAnswer`). Na primeira dobra, o veredito com o
 * perfil de risco e as quatro pontuações lado a lado; embaixo, um painel por
 * dimensão com as regras agrupadas pelo estado (pontos a ver, ok, sem dado,
 * desligadas), todas à vista; no fim, pontos de atenção, destaques e as fontes.
 *
 * As referências de preço e os resultados trimestrais são as outras páginas da
 * área (`#/analise/referencias`, `#/analise/resultados`); o comparador, o
 * rastreador, os seguidos e a página do ativo ficam em Mercado.
 */
export function AnalysisScreen() {
  const analysis = useAnalysis();
  const all = useIsAllScope();
  const data = analysis.data;
  const measured = data ? measuredOf(data) : 0;

  return (
    <Page className="analysis">
      <PageHeader
        title="A carteira está dentro das suas regras?"
        summary={data ? analysisAnswer(data.dimensions, data.attention_count, measured) : undefined}
        infoLabel="Sobre a análise"
        info={
          <>
            O que olhar além da meta por classe: diversificação, proventos, rentabilidade e a qualidade dos ativos. Cada
            dimensão mostra quantas das suas regras estão ok, com o número exato. Regra sem dado para medir fica de fora
            da conta; ela não conta como falha.
          </>
        }
        actions={
          <>
            <HowToReadToggle />
            {/* As regras são de cada carteira: em "Todas", só para ler (o Bazin e os prêmios, que são da pessoa, mudam lá). */}
            <a className="link-btn" href="#/ajustes/analise">
              {all ? "Ver as regras" : "Ajustar as regras"}
            </a>
          </>
        }
      />

      {analysis.isPending && (
        <GlassCard as="section" aria-label="Carregando a análise" className="analysis__loading">
          <Skeleton height={28} width="55%" />
          <Skeleton height={64} />
          <Skeleton height={140} />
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
      {analysis.data && <Report analysis={analysis.data} />}
    </Page>
  );
}

function Report({ analysis }: Readonly<{ analysis: Analysis }>) {
  return (
    <>
      <div className="analysis__top">
        <Verdict analysis={analysis} />
        <div className="analysis__scores">
          <DimensionScores dimensions={analysis.dimensions} />
          <HowToRead
            className="analysis__reading"
            yours={scoresReading(analysis.dimensions)}
            measures="Quantas das suas regras ligadas, com dado para medir, estão dentro do limite que você definiu, por dimensão."
            scale="100% quer dizer todas as regras medidas dentro do limite. Regra sem dado fica fora da conta e não conta como falha. Não é nota da carteira: os limites são seus, em Ajustes › Regras da análise."
          />
        </div>
      </div>
      {analysis.dimensions.map((dimension) => (
        <DimensionCard key={dimension.id} dimension={dimension} />
      ))}
      <Grid cols={2} alignStart>
        <AttentionCard attention={analysis.attention} />
        <HighlightsCard highlights={analysis.highlights} />
      </Grid>
      <SourcesCard analysis={analysis} />
    </>
  );
}

/** Quantas regras ligadas têm dado para medir, somando as dimensões. */
function measuredOf(analysis: Analysis): number {
  return analysis.dimensions.reduce((sum, d) => sum + (d.score?.measured ?? 0), 0);
}

/**
 * O número do veredito: os pontos a ver, a carteira nos limites ou ainda sem
 * o que medir. A frase com a conta e o onde é a resposta da tela, no `summary`
 * do cabeçalho; aqui fica o número em destaque e, sem o que medir, o que fazer
 * em seguida. São `<span>` porque vão dentro do `<output>`, que só aceita
 * conteúdo de frase; a coluna do veredito (flex) as empilha.
 */
function VerdictLines({ attention, calm }: Readonly<{ attention: number; calm: boolean }>) {
  if (attention > 0) return <span className="analysis__count">{attentionText(attention)}</span>;
  if (calm) return <span className="analysis__count">Nenhum ponto a ver</span>;
  return (
    <>
      <span className="analysis__count">Ainda sem o que medir</span>
      <span className="analysis__hint">
        <a className="link-btn" href="#/carteira">
          Cadastre ativos
        </a>
        ,{" "}
        <a className="link-btn" href="#/ajustes/metas">
          defina as metas
        </a>{" "}
        e registre proventos para as regras terem o que olhar. Ligadas e sem dado, elas aparecem em “Sem dado”.
      </span>
    </>
  );
}

/**
 * O veredito, com o perfil de risco logo abaixo: o primeiro bloco da tela, no
 * canto de cima à esquerda (quantos pontos passaram do limite).
 */
function Verdict({ analysis }: Readonly<{ analysis: Analysis }>) {
  const measured = measuredOf(analysis);
  const calm = analysis.attention_count === 0 && measured > 0;

  return (
    <GlassCard as="section" className="panel analysis__verdict" aria-label="Resumo">
      <div className="analysis__verdict-head">
        <Plumb state={calm ? "settled" : "idle"} size={44} label={calm ? "Prumo no eixo" : "Prumo"} />
        <output className="analysis__verdict-text">
          <VerdictLines attention={analysis.attention_count} calm={calm} />
        </output>
      </div>
      <ProfileCard profile={analysis.profile} />
    </GlassCard>
  );
}

const ORIGIN: Record<string, string> = {
  b3_stocks: "Classificação Setorial da B3",
  cvm_reits: "informe mensal de FII da CVM (tipo pelo balanço do fundo)",
};

/** De onde vêm os dados: recolhido no fim, com o aviso de falha à mostra na frase fechada. */
function SourcesCard({ analysis }: Readonly<{ analysis: Analysis }>) {
  const failing = analysis.sources.filter((source) => source.failing).length;

  return (
    <GlassCard as="section" className="panel panel--compact analysis__sources" aria-label="De onde vêm os dados">
      <Disclosure
        summary="De onde vêm os dados"
        count={failing > 0 ? `${failing} ${plural(failing, ["fonte falhou", "fontes falharam"])}` : undefined}
      >
        <ul className="source-list">
          {analysis.sources.map((source) => (
            <li key={source.source}>
              <strong>Setor de {CLASS_META[source.asset_class].label}</strong>: {ORIGIN[source.source]}.{" "}
              {source.updated_at ? `Atualizado ${formatRelative(source.updated_at)}.` : "Ainda não buscado."}
              {source.failing && (
                <span className="source-list__warn">
                  {" "}
                  A última busca falhou{source.updated_at ? "; vale a anterior" : ""}. O Prumo tenta de novo sozinho.
                </span>
              )}
            </li>
          ))}
          <li>
            <strong>Ações e REITs dos EUA, cripto e renda fixa</strong>: sem setor. A fonte pública dos EUA (SEC) exige
            identificar quem consulta com nome e e-mail, e o Prumo não envia dado de ninguém.
          </li>
          <li>
            <strong>Rentabilidade</strong>: a série de cotas do Desempenho contra CDI e IPCA (Banco Central) e o
            Ibovespa. Janela que a série não cobre fica sem dado.
          </li>
        </ul>
        {analysis.unclassified_count > 0 && (
          <p className="field__hint">
            {analysis.unclassified_count} {plural(analysis.unclassified_count, ["ativo", "ativos"])} em Ações Nacionais
            ou FIIs sem setor na fonte (comum em papel novo ou fundo sem informe).{" "}
            {plural(analysis.unclassified_count, ["Ele", "Eles"])} não entra
            {analysis.unclassified_count === 1 ? "" : "m"} nas regras de setor.
          </p>
        )}
      </Disclosure>
    </GlassCard>
  );
}
