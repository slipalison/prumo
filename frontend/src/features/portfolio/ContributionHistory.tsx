import { motion } from "motion/react";
import { useRef, useState } from "react";
import { useObjectives } from "../../api/objectivesQueries";
import { useContributionHistory } from "../../api/queries";
import { usePortfolioName, useShowsPortfolioOfItems } from "../../app/portfolioScope";
import { Panel } from "../../components/Layout";
import { Skeleton } from "../../components/Skeleton";
import { SortBar } from "../../components/SortBar";
import { cx } from "../../lib/cx";
import { formatDateTime } from "../../lib/format";
import { listItem } from "../../lib/motion";
import { useMoney } from "../../lib/privacy";
import { assetName } from "../../lib/rating";
import { orderKey, orderParams } from "../../lib/sort";
import { useReorderGlide } from "../../lib/useReorderGlide";
import { useServerSort, useSort, withCount } from "../../lib/useSort";
import { contributionStrategyLine } from "../strategy/strategyStory";
import { historySortSpec, historySubtitle } from "./historyOrder";

/**
 * O histórico de aportes, aberto no fim da coluna ao lado das classes: é o
 * livro dos aportes (o que se comprou em cada um), e recolhido ele passava por
 * função escondida. Vazio, diz como o primeiro aporte chega aqui; com erro, dá
 * para tentar de novo sem recarregar a tela.
 *
 * A ordem é do servidor, antes do teto de 200 (docs/design.md, "Ordenar
 * tabelas e listas"): trocar de ordem pede de novo, a lista de agora fica um
 * tom abaixo até a nova chegar, e o subtítulo diz o recorte.
 */
export function ContributionHistory() {
  const showPortfolio = useShowsPortfolioOfItems();
  const nameOf = usePortfolioName();
  const spec = historySortSpec(showPortfolio, nameOf);
  const requested = useSort(spec, { count: 0, server: true });
  // Caso A: sempre há uma ordem em vigor, e ela vai por escrito no pedido.
  const order = orderParams(spec, requested.state) ?? { sort: "created_at", direction: "desc" as const };
  const contributions = useContributionHistory(order);
  useServerSort(requested, contributions);
  const money = useMoney();
  const objectives = useObjectives();
  const objectiveOf = (id: string | null | undefined) => (id ? (objectives.data?.objectives.find((o) => o.id === id) ?? null) : null);

  // A lista anterior fica na tela até a nova chegar, inclusive quando a nova falha.
  const [lastData, setLastData] = useState(contributions.data);
  if (contributions.data && contributions.data !== lastData) setLastData(contributions.data);
  const data = contributions.data ?? (requested.pending ? lastData : undefined);
  const sort = withCount(requested, data?.length ?? 0);
  const refreshing = requested.pending;
  const list = useRef<HTMLOListElement>(null);
  useReorderGlide(list, sort.enabled ? spec.id : "", `${orderKey(sort.displayed)}#${(data ?? []).map((c) => c.id).join(",")}`);

  return (
    <Panel compact titleAs="h2" className="history" title="Histórico de aportes" subtitle={historySubtitle(data?.length, spec, sort.displayed)}>
      {contributions.isPending && !data && <Skeleton height={56} radius={16} />}
      {/* A falha de uma ordem nova é do "Ordenar por" (a lista anterior fica); esta é a da primeira carga. */}
      {contributions.isError && !data && (
        <p className="field__hint">
          Não consegui carregar o histórico agora.{" "}
          <button type="button" className="link-btn" onClick={() => void contributions.refetch()}>
            Tentar de novo
          </button>
        </p>
      )}
      {data?.length === 0 && (
        <p className="field__hint">
          Nenhum aporte registrado ainda. Calcule um em <a href="#/aportar">Aportar</a> e marque o que comprou: ele aparece aqui.
        </p>
      )}
      {data && data.length > 0 && (
        <>
          <SortBar sort={sort} className="history__sort" />
          <ol ref={list} className={cx("history__list", refreshing && "is-refreshing")} aria-busy={refreshing || undefined}>
            {data.map((contribution, index) => (
              <motion.li key={contribution.id} data-key={contribution.id} className="history__item" {...listItem(index)}>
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
        </>
      )}
    </Panel>
  );
}
