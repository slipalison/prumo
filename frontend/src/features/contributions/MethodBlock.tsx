import type { ContributionsOverview } from "../../api/contributionsTypes";
import { Panel } from "../../components/Layout";
import { Term } from "../../components/Term";
import { isoDay } from "../../lib/dates";
import { joinNames, plural } from "../../lib/format";
import { useMoney } from "../../lib/privacy";
import { objectivesBridge, performanceBridge } from "./contributionsStory";

type MethodProps = {
  overview: Pick<ContributionsOverview, "opening" | "excluded" | "bridges" | "period">;
  /**
   * Liga o chip "Saldo inicial" da lista e leva até ela. `since`: o saldo
   * inicial é de antes do período à vista; a página abre em Datas desde ele.
   */
  onShowOpening: (since: string | null) => void;
};

/** "12 ativos entraram como saldo inicial em 01/03/2024 (R$ 48.300,00 pelo preço daquele dia; 4 deles sem preço médio)." */
function openingText(opening: NonNullable<ContributionsOverview["opening"]>, brl: (value: number) => string): string {
  const days = opening.first === opening.last ? `em ${isoDay(opening.first, true)}` : `de ${isoDay(opening.first, true)} a ${isoDay(opening.last, true)}`;
  const notes = [`${brl(opening.value_at_day_price)} pelo preço daquele dia`];
  if (opening.unpriced_assets > 0) notes.push(`${opening.unpriced_assets} sem preço no dia, fora desse valor`);
  if (opening.unknown_cost_assets > 0) notes.push(`${opening.unknown_cost_assets} sem preço médio`);
  const assets = `${opening.assets} ${plural(opening.assets, ["ativo entrou", "ativos entraram"])}`;
  return `${assets} como saldo inicial ${days} (${notes.join("; ")}).`;
}

/**
 * O que entra nesta página (proposta § 4.9): o bloco de método, aberto, no
 * fim, no padrão de "De onde vêm os dados" da Análise. Diz o saldo inicial
 * (com o botão que o mostra na lista), o que conta, o que fica fora e as
 * pontes com o Desempenho e com os Objetivos, com os números.
 */
export function MethodBlock({ overview, onShowOpening }: Readonly<MethodProps>) {
  const money = useMoney();
  const { opening, excluded, bridges, period } = overview;
  // O saldo inicial de antes do período não aparece na lista dele: o botão diz que o período muda.
  const since = opening && opening.first < period.from ? opening.first : null;
  const performance = performanceBridge(bridges, money);
  const objectives = objectivesBridge(bridges, money);
  const left = [
    excluded.corporate_events > 0 ? `${excluded.corporate_events} ${plural(excluded.corporate_events, ["evento", "eventos"])} de desdobramento, grupamento ou bonificação` : null,
    excluded.adjustments > 0 ? `${excluded.adjustments} ${plural(excluded.adjustments, ["ajuste", "ajustes"])} de quantidade` : null,
    excluded.transfers > 0 ? `${excluded.transfers} ${plural(excluded.transfers, ["transferência", "transferências"])} entre carteiras` : null,
    excluded.removed_assets > 0 ? `${excluded.removed_assets} ${plural(excluded.removed_assets, ["ativo removido", "ativos removidos"])}` : null,
  ].filter((part): part is string => part !== null);

  return (
    <Panel compact titleAs="h2" className="contrib-method" title="O que entra nesta página">
      <ul className="source-list contrib-method__list">
        {opening && (
          <li>
            <strong>
              <Term id="saldo-inicial">Saldo inicial</Term>
            </strong>
            : {openingText(opening, money.brl)} O Prumo não sabe quando nem por quanto você os comprou, então eles não contam como aporte. Para
            trazê-los, <a href="#/carteira/importar-b3">importe as negociações da B3</a>.{" "}
            <button type="button" className="link-btn contrib-method__show" onClick={() => onShowOpening(since)}>
              {since ? `Mostrar na lista, desde ${isoDay(since, true)}` : "Mostrar na lista"}
            </button>
          </li>
        )}
        <li>
          <strong>O que conta</strong>: cada dia de compras numa carteira é um aporte, pelo valor das compras com as taxas. As vendas,
          resgates e amortizações entram como retiradas: descontam no <Term id="aporte-liquido">aporte líquido</Term>, nunca na média.
          Provento reinvestido aparece como a compra feita com ele; o provento em si está na <a href="#/renda">Renda</a>.
        </li>
        <li>
          <strong>O que fica fora</strong>: saldo inicial, transferências entre carteiras, desdobramento, grupamento, bonificação, ajuste de
          quantidade e o livro de ativo removido.
          {left.length > 0 && ` Neste período: ${joinNames(left)}.`}
        </li>
        {performance && (
          <li>
            <strong>Ponte com o Desempenho</strong>: {performance}
          </li>
        )}
        {objectives && (
          <li>
            <strong>Ponte com os Objetivos</strong>: {objectives}
          </li>
        )}
      </ul>
    </Panel>
  );
}
