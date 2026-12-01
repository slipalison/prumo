import type { PendingTransfer } from "../../api/taxTypes";
import { Panel } from "../../components/Layout";
import { isoDay } from "../../lib/dates";
import { plural } from "../../lib/format";
import type { Money } from "../../lib/money";
import { useMoney } from "../../lib/privacy";
import { DoubtTip } from "./DoubtTip";

/** Para onde a perna foi (ou de onde veio): a carteira do outro lado e o titular dela. */
function counterpartText(item: PendingTransfer): string {
  const other = item.counterpart === "not_taxed" ? "fora do IR" : `de ${item.counterpart_taxpayer ?? "outro titular"}`;
  return item.direction === "out"
    ? `de ${item.portfolio} para ${item.counterpart_portfolio} (${other})`
    : `de ${item.counterpart_portfolio} (${other}) para ${item.portfolio}`;
}

function amountText(item: PendingTransfer, money: Money): string {
  const quantity = money.quantity(item.quantity, !Number.isInteger(item.quantity));
  return item.unit_cost === null ? `${quantity} a custo desconhecido` : `${quantity} a ${money.brl(item.unit_cost)} cada`;
}

/**
 * As transferências entre carteiras de titulares diferentes (ou com uma fora
 * do IR): o Prumo não sabe se foi doação, venda fora da bolsa ou acerto de
 * cadastro, e não calcula imposto nenhum sobre o ticker (ir.md § 5.15). À
 * vista, porque muda o que a pessoa leva ao contador.
 */
export function PendingTransfersPanel({ pending }: Readonly<{ pending: PendingTransfer[] }>) {
  const money = useMoney();
  const count = pending.length;
  return (
    <Panel
      className="tax-pending"
      title={`${count} ${plural(count, ["transferência entre titulares", "transferências entre titulares"])} sem imposto calculado`}
      subtitle="O ticker sai da conta inteira dos dois lados"
      actions={<DoubtTip doubt="transfer_between_taxpayers" text />}
    >
      <ul className="tax-skipped" aria-label="Transferências pendentes">
        {pending.map((item) => (
          <li key={`${item.symbol}-${item.date}-${item.direction}-${item.counterpart_portfolio}`}>
            <span>
              <strong>{item.symbol}</strong> · {isoDay(item.date, true)} · {amountText(item, money)}
            </span>
            <span className="field__hint">{counterpartText(item)}</span>
          </li>
        ))}
      </ul>
    </Panel>
  );
}
