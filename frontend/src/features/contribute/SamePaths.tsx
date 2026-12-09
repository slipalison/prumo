import type { PathPlan } from "../../api/strategy";
import { usePathPlans } from "../../api/strategyQueries";
import { paramsOf, type StrategyClassShare, type StrategyParams } from "../../api/strategyTypes";
import { DataTable, type DataColumn } from "../../components/DataTable";
import { Panel } from "../../components/Layout";
import { Term } from "../../components/Term";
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
  /** Tocar num caminho troca o seletor (e refaz o plano). */
  onPick: (params: StrategyParams) => void;
};

/** Um caminho que dá para escolher: o plano do servidor e o caminho no formato do seletor. */
type Row = { plan: PathPlan; params: StrategyParams; selected: boolean };

function pathKey(plan: PathPlan): string {
  return `${plan.strategy.kind}:${plan.custom ? "custom" : plan.strategy.classes.map((c) => c.asset_class).join(",")}`;
}

/** O nome do caminho é o botão que o escolhe; as marcas (sob medida, só os da carteira) vão ao lado, fora do nome. */
function PathCell({ row, onPick }: Readonly<{ row: Row; onPick: (params: StrategyParams) => void }>) {
  const { plan, params, selected } = row;
  return (
    <span className="same-paths__path">
      <button type="button" className="same-paths__pick" aria-pressed={selected} onClick={() => onPick(params)}>
        <span className="same-paths__dot" aria-hidden="true" />
        {pathName(params)}
      </button>
      {plan.custom && <span className="same-paths__tag">sob medida</span>}
      {params.kind === "basket" && <span className="same-paths__tag">só os da carteira recebem</span>}
    </span>
  );
}

/**
 * "O mesmo valor em cada caminho" (telas-f1 § 3.3), em largura inteira depois
 * dos avisos e dos objetivos: uma linha por caminho, com quanto é investido, a
 * renda a mais por mês nas duas bases e a distância da meta da carteira depois
 * (com a palavra, nunca seta). Os números de cada coluna se comparam de cima
 * para baixo; o nome de cada caminho é o botão que o escolhe no seletor. A
 * cesta pelos seus critérios é uma das linhas: nela só os membros que já estão
 * na carteira recebem. Uma chamada só (`POST /plans/paths`); se ela falha, o
 * painel some e o plano segue inteiro.
 */
export function SamePaths({ amount, mix, basket, objectiveId, current, onPick }: Readonly<SamePathsProps>) {
  const money = useMoney();
  const query = usePathPlans(amount, { mix, basket, objectiveId });
  const paths = query.data?.paths ?? [];
  if (query.isError || paths.length === 0) return null;
  const rows: Row[] = paths.flatMap((plan) => {
    const params = paramsOf(plan.strategy);
    return params ? [{ plan, params, selected: sameParams(params, current) }] : [];
  });

  const columns: DataColumn<Row>[] = [
    { key: "path", label: "Caminho", rowHeader: true, cell: (row) => <PathCell row={row} onPick={onPick} /> },
    { key: "invested", label: "Investido", align: "end", cell: (row) => money.brl(row.plan.goal_effect.invested) },
    {
      key: "income",
      label: "Renda a mais por mês, média · 12 meses",
      header: (
        <>
          Renda a mais por mês
          <span className="same-paths__basis">média · 12 meses</span>
        </>
      ),
      align: "end",
      cell: (row) => `${money.brl(row.plan.goal_effect.income_added)} · ${money.brl(row.plan.goal_effect.income_added_12m)}`,
    },
    { key: "distance", label: "Meta da carteira depois", align: "end", cell: (row) => samePathDistance(row.plan.goal_effect) },
  ];

  return (
    <Panel
      className="same-paths"
      title={samePathsTitle(amount, paths, money)}
      subtitle={
        <>
          O plano de cada caminho para o mesmo valor; a renda pela <Term id="media-5-anos">média de até 5 anos</Term> · 12 meses. Tocar
          no nome de um caminho o escolhe no seletor.
        </>
      }
    >
      <DataTable
        caption="Caminhos para o mesmo valor"
        columns={columns}
        rows={rows}
        rowKey={(row) => pathKey(row.plan)}
        rowClassName={(row) => (row.selected ? "is-current" : undefined)}
        className="same-paths__table"
      />
    </Panel>
  );
}
