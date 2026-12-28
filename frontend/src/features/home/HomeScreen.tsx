import type { Portfolio } from "../../api/types";
import { useIsAllScope } from "../../app/portfolioScope";
import { ErrorBoundary } from "../../components/ErrorBoundary";
import { GlassCard } from "../../components/GlassCard";
import { Page, PageHeader } from "../../components/Layout";
import { navigate } from "../../lib/route";
import { PageIndex } from "../market/PageIndex";
import { FirstUse, Welcome } from "../onboarding/FirstUse";
import { POSITIONS_RESULT_HREF } from "../portfolio/compositionLinks";
import { DayResultCard } from "../portfolio/DayResultCard";
import { PatrimonyCard, ReturnCard } from "../portfolio/PortfolioStrip";
import { ProfitSummary } from "../portfolio/ProfitSummary";
import { AllScopeNote } from "../portfolios/AllScope";
import { ClassGoals, GOALS_ID } from "./ClassGoals";
import { DayAnswer } from "./DayAnswer";
import { HomeMovers, MOVERS_ID } from "./HomeMovers";
import { HomeNews, NEWS_ID } from "./HomeNews";
import { HomeNumber, HomePart } from "./HomePart";
import { DAY_UNREAD } from "./homeStory";
import { ObjectivesSummary, OBJECTIVES_ID } from "./ObjectivesSummary";
import "./home.css";

const MOVERS_LINK = { id: MOVERS_ID, label: "Altas e baixas" };
const GOALS_LINK = { id: GOALS_ID, label: "Metas" };
const REST_LINKS = [
  { id: OBJECTIVES_ID, label: "Objetivos" },
  { id: NEWS_ID, label: "Notícias" },
];

/** Os quatro números de hoje, os mesmos da Carteira: cada rótulo leva à tela que explica o número. */
function HomeNumbers({ portfolio }: Readonly<{ portfolio: Portfolio }>) {
  return (
    <GlassCard as="section" className="home-numbers m-enter" aria-label="Resumo">
      <HomeNumber name="Patrimônio" className="stat-card--hero">
        <PatrimonyCard portfolio={portfolio} href="#/carteira" />
      </HomeNumber>
      <HomeNumber name="Resultado do dia">
        <DayResultCard assets={portfolio.assets} />
      </HomeNumber>
      <HomeNumber name="Rentabilidade no mês" className="month-return">
        <ReturnCard href="#/desempenho" />
      </HomeNumber>
      <HomeNumber name="Lucro total">
        <ProfitSummary profit={portfolio.profit} href={POSITIONS_RESULT_HREF} />
      </HomeNumber>
    </GlassCard>
  );
}

/**
 * Início, a abertura do app (docs/design.md, "Início"): "como está a carteira
 * hoje?". A frase do alto responde; embaixo, o resumo, as altas e baixas, as
 * metas ao lado dos objetivos e as notícias. É uma tela de leitura: cada bloco é
 * menor que a tela do assunto e leva até ela. Cada um busca o que mostra e cai
 * sozinho (`HomePart`).
 */
export function HomeScreen({ portfolio }: Readonly<{ portfolio: Portfolio }>) {
  const all = useIsAllScope();
  const { assets } = portfolio;
  const empty = assets.length === 0;
  return (
    <FirstUse portfolio={portfolio} onCalculate={() => navigate("aportar")}>
      {(start) => (
        <Page className="home">
          <PageHeader
            title={all ? "Como estão as carteiras hoje?" : "Como está a carteira hoje?"}
            summary={
              empty ? undefined : (
                <ErrorBoundary renderFallback={() => <span className="home-answer">{DAY_UNREAD}</span>}>
                  <DayAnswer assets={assets} />
                </ErrorBoundary>
              )
            }
          />
          {!empty && <HomeNumbers portfolio={portfolio} />}
          {empty && all && <AllScopeNote action="adicionar o primeiro ativo" />}
          {empty && !all && <Welcome onStart={start} titleAs="h2" />}
          <div className="home__index">
            <PageIndex items={empty ? [MOVERS_LINK, ...REST_LINKS] : [MOVERS_LINK, GOALS_LINK, ...REST_LINKS]} />
          </div>
          <HomeMovers assets={assets} withOwn={!empty} />
          <div className="home-plans">
            {!empty && (
              <HomePart what="as metas" title="Metas por classe" id={GOALS_ID}>
                <ClassGoals classes={portfolio.classes} index={4} />
              </HomePart>
            )}
            <HomePart what="os objetivos" title="Objetivos" id={OBJECTIVES_ID}>
              <ObjectivesSummary index={5} />
            </HomePart>
          </div>
          <HomePart what="as notícias" title="Notícias" id={NEWS_ID}>
            <HomeNews assets={assets} index={6} />
          </HomePart>
        </Page>
      )}
    </FirstUse>
  );
}
