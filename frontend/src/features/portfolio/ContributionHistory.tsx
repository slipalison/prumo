import { motion } from "motion/react";
import { useObjectives } from "../../api/objectivesQueries";
import { useContributions } from "../../api/queries";
import { usePortfolioName, useShowsPortfolioOfItems } from "../../app/portfolioScope";
import { Panel } from "../../components/Layout";
import { Skeleton } from "../../components/Skeleton";
import { formatDateTime, plural } from "../../lib/format";
import { listItem } from "../../lib/motion";
import { useMoney } from "../../lib/privacy";
import { assetName } from "../../lib/rating";
import { contributionStrategyLine } from "../strategy/strategyStory";

/** O subtítulo: quantos aportes há (nada enquanto carrega ou com a lista vazia). */
function historyCount(count: number | undefined): string | undefined {
  if (count === undefined || count === 0) return undefined;
  return `${count} ${plural(count, ["aporte registrado", "aportes registrados"])}, do mais novo para o mais antigo`;
}

/**
 * O histórico de aportes, aberto no fim da coluna ao lado das classes: é o
 * livro dos aportes (o que se comprou em cada um), e recolhido ele passava por
 * função escondida. Vazio, diz como o primeiro aporte chega aqui; com erro, dá
 * para tentar de novo sem recarregar a tela.
 */
export function ContributionHistory() {
  const showPortfolio = useShowsPortfolioOfItems();
  const nameOf = usePortfolioName();
  const contributions = useContributions();
  const money = useMoney();
  const objectives = useObjectives();
  const objectiveOf = (id: string | null | undefined) => (id ? (objectives.data?.objectives.find((o) => o.id === id) ?? null) : null);

  return (
    <Panel compact titleAs="h2" className="history" title="Histórico de aportes" subtitle={historyCount(contributions.data?.length)}>
      {contributions.isPending && <Skeleton height={56} radius={16} />}
      {contributions.isError && (
        <p className="field__hint">
          Não consegui carregar o histórico agora.{" "}
          <button type="button" className="link-btn" onClick={() => void contributions.refetch()}>
            Tentar de novo
          </button>
        </p>
      )}
      {contributions.data?.length === 0 && (
        <p className="field__hint">
          Nenhum aporte registrado ainda. Calcule um em <a href="#/aportar">Aportar</a> e marque o que comprou: ele aparece aqui.
        </p>
      )}
      {contributions.data && contributions.data.length > 0 && (
        <ol className="history__list">
          {contributions.data.map((contribution, index) => (
            <motion.li key={contribution.id} className="history__item" {...listItem(index)}>
              <div className="history__head">
                <span className="history__date">
                  {formatDateTime(contribution.created_at)}
                  {/* Em "Todas", de que carteira foi o aporte. */}
                  {showPortfolio && nameOf(contribution.portfolio_id) && (
                    <span className="muted"> · {nameOf(contribution.portfolio_id)}</span>
                  )}
                </span>
                <strong className="history__value">{money.brl(contribution.invested)}</strong>
              </div>
              <p className="history__items">
                {contribution.items
                  .map((item) => `${money.quantity(item.quantity, !Number.isInteger(item.quantity))} ${assetName(item)}`)
                  .join(" · ")}
              </p>
              <p className="history__path">{contributionStrategyLine(contribution, objectiveOf(contribution.strategy?.objective_id), money)}</p>
            </motion.li>
          ))}
        </ol>
      )}
    </Panel>
  );
}
