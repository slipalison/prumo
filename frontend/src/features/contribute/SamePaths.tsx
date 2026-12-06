import type { PathPlan } from "../../api/strategy";
import { usePathPlans } from "../../api/strategyQueries";
import { paramsOf, type StrategyClassShare, type StrategyParams } from "../../api/strategyTypes";
import { Panel } from "../../components/Layout";
import { Term } from "../../components/Term";
import { cx } from "../../lib/cx";
import { useMoney } from "../../lib/privacy";
import { pathName, sameParams, samePathDistance, samePathsTitle } from "../strategy/strategyStory";

type SamePathsProps = {
  /** O valor do plano na tela. */
  amount: number;
  /** O direcionado sob medida do seletor, quando há (vira a última linha). */
  mix: readonly StrategyClassShare[] | null;
  /** As classes da cesta no seletor, quando é a cesta (sem elas, as que servem à cesta, pela meta). */
  basket: readonly StrategyClassShare[] | null;
  /** O objetivo do aporte (a cesta de um objetivo de renda tira quem parou de pagar). */
  objectiveId: string | null;
  /** O caminho do seletor agora: a linha dele fica marcada. */
  current: StrategyParams;
  /** Tocar numa linha troca o seletor (e refaz o plano). */
  onPick: (params: StrategyParams) => void;
};

/**
 * "O mesmo valor em cada caminho" (telas-f1 § 3.3), no fim do plano: uma
 * linha por caminho, com quanto é investido, a distância da meta da carteira
 * depois (com a palavra, nunca seta) e a renda a mais por mês nas duas bases.
 * A cesta pelos seus critérios é uma das linhas: nela só os membros que já
 * estão na carteira recebem. Uma chamada só (`POST /plans/paths`); se ela
 * falha, o painel some e o plano segue inteiro.
 */
export function SamePaths({ amount, mix, basket, objectiveId, current, onPick }: Readonly<SamePathsProps>) {
  const money = useMoney();
  const query = usePathPlans(amount, { mix, basket, objectiveId });
  const paths = query.data?.paths ?? [];
  if (query.isError || paths.length === 0) return null;

  return (
    <Panel
      className="same-paths"
      title={samePathsTitle(amount, paths, money)}
      subtitle={
        <>
          O plano de cada caminho para o mesmo valor; a renda pela <Term id="media-5-anos">média de até 5 anos</Term> · 12 meses. Tocar
          num caminho o escolhe no seletor.
        </>
      }
    >
      <ul className="same-paths__list" aria-label="Caminhos para o mesmo valor">
        {paths.map((plan) => (
          <SamePathRow key={pathKey(plan)} plan={plan} current={current} onPick={onPick} />
        ))}
      </ul>
    </Panel>
  );
}

function pathKey(plan: PathPlan): string {
  return `${plan.strategy.kind}:${plan.custom ? "custom" : plan.strategy.classes.map((c) => c.asset_class).join(",")}`;
}

function SamePathRow({ plan, current, onPick }: Readonly<{ plan: PathPlan; current: StrategyParams; onPick: (params: StrategyParams) => void }>) {
  const money = useMoney();
  const params = paramsOf(plan.strategy);
  if (!params) return null;
  const effect = plan.goal_effect;
  const selected = sameParams(params, current);
  return (
    <li>
      <button type="button" className={cx("same-paths__row", selected && "is-current")} aria-pressed={selected} onClick={() => onPick(params)}>
        <span className="same-paths__name">
          {pathName(params)}
          {plan.custom && <span className="same-paths__tag">sob medida</span>}
          {params.kind === "basket" && <span className="same-paths__tag">só os da carteira recebem</span>}
        </span>
        <span className="same-paths__cell">
          <span className="same-paths__label">Investido</span>
          {money.brl(effect.invested)}
        </span>
        <span className="same-paths__cell">
          <span className="same-paths__label">Distância depois</span>
          {samePathDistance(effect)}
        </span>
        <span className="same-paths__cell">
          <span className="same-paths__label">Renda a mais por mês</span>
          {money.brl(effect.income_added)} · {money.brl(effect.income_added_12m)}
        </span>
      </button>
    </li>
  );
}
