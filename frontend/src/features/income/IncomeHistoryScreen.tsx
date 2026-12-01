import { errorMessage } from "../../api/client";
import { useIncomeSummary } from "../../api/incomeQueries";
import { GlassCard } from "../../components/GlassCard";
import { HowToReadToggle } from "../../components/HowToRead";
import { Page, PageHeader, Panel } from "../../components/Layout";
import { MagneticButton } from "../../components/MagneticButton";
import { Skeleton } from "../../components/Skeleton";
import { useMoney } from "../../lib/privacy";
import { IncomeHistory } from "./IncomeHistory";
import { historyAnswer } from "./incomeStory";
import { TypicalMonthsPanel } from "./TypicalMonthsPanel";

/**
 * Renda › Histórico (`#/renda/historico`): como a renda evoluiu. O histórico do
 * livro, com as quatro visões e o recorte, e os meses em que cada ativo costuma
 * pagar (do histórico de 5 anos da fonte, não só do livro). A resposta do topo
 * diz desde quando há provento e o ano que mais rendeu; o título das barras
 * compara os últimos 12 meses.
 */
export function IncomeHistoryScreen() {
  const summary = useIncomeSummary();
  const money = useMoney();
  const hasLedger = (summary.data?.years.length ?? 0) > 0;

  return (
    <Page className="income">
      <PageHeader
        title="Como a renda evoluiu?"
        summary={summary.data ? historyAnswer(summary.data, money) : undefined}
        info="O que entrou mês a mês e ano a ano desde o primeiro provento lançado, e os meses em que cada ativo costuma pagar. Informa, não recomenda."
        infoLabel="Sobre o histórico da renda"
        actions={<HowToReadToggle />}
      />

      {summary.isPending && <Skeleton height={260} radius={22} />}
      {summary.isError && (
        <GlassCard as="section" className="state-card" role="alert">
          <h2 className="state-card__title">Não consegui carregar o histórico</h2>
          <p className="state-card__text">{errorMessage(summary.error)}</p>
          <MagneticButton onClick={() => void summary.refetch()}>Tentar de novo</MagneticButton>
        </GlassCard>
      )}
      {summary.data && hasLedger && <IncomeHistory monthlyGoal={summary.data.goal?.target ?? null} />}
      {summary.data && !hasLedger && (
        <Panel title="Histórico de proventos">
          <p className="field__hint">
            O histórico começa no primeiro provento do livro. Lance um em{" "}
            <a className="link-btn" href="#/renda">
              Renda › Proventos
            </a>{" "}
            ou traga os da B3 em{" "}
            <a className="link-btn" href="#/carteira/importar-b3">
              Carteira › Importar da B3
            </a>
            .
          </p>
        </Panel>
      )}

      <TypicalMonthsPanel />
    </Page>
  );
}
