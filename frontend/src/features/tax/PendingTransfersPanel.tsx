import { useRef } from "react";
import type { PendingTransfer } from "../../api/taxTypes";
import { Panel } from "../../components/Layout";
import { SortBar } from "../../components/SortBar";
import { isoDay } from "../../lib/dates";
import { plural } from "../../lib/format";
import type { Money } from "../../lib/money";
import { useMoney } from "../../lib/privacy";
import { orderKey, sortRows, type SortSpec } from "../../lib/sort";
import { useReorderGlide } from "../../lib/useReorderGlide";
import { useSort } from "../../lib/useSort";
import { DoubtTip } from "./DoubtTip";

/** As transferências pendentes (`impostos.transferencias`): o padrão é a ordem em que a apuração as achou. */
const TRANSFERS_SORT: SortSpec<PendingTransfer> = {
  id: "impostos.transferencias",
  defaultLabel: "na ordem da apuração",
  fields: [
    { key: "symbol", label: "Ativo", kind: "text", value: (item) => item.symbol },
    { key: "date", label: "Data", kind: "date", value: (item) => item.date },
    { key: "quantity", label: "Quantidade", kind: "number", value: (item) => item.quantity },
    // Saída antes de entrada: a ordem em que a frase da linha conta ("de X para Y").
    { key: "direction", label: "Sentido", kind: "ordinal", rank: ["out", "in"], value: (item) => item.direction },
    { key: "counterpart", label: "Outra carteira", kind: "text", value: (item) => item.counterpart_portfolio },
  ],
};

const transferKey = (item: PendingTransfer) => `${item.symbol}-${item.date}-${item.direction}-${item.counterpart_portfolio}`;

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
  const sort = useSort(TRANSFERS_SORT, { count });
  const rows = sortRows(pending, TRANSFERS_SORT, sort.state);
  const list = useRef<HTMLUListElement>(null);
  useReorderGlide(list, sort.enabled ? TRANSFERS_SORT.id : "", orderKey(sort.state));
  return (
    <Panel
      className="tax-pending"
      title={`${count} ${plural(count, ["transferência entre titulares", "transferências entre titulares"])} sem imposto calculado`}
      subtitle="O ticker sai da conta inteira dos dois lados"
      actions={<DoubtTip doubt="transfer_between_taxpayers" text />}
    >
      <SortBar sort={sort} />
      <ul ref={list} className="tax-skipped" aria-label="Transferências pendentes">
        {rows.map((item) => {
          const key = transferKey(item);
          return (
            <li key={key} data-key={key}>
              <span>
                <strong>{item.symbol}</strong> · {isoDay(item.date, true)} · {amountText(item, money)}
              </span>
              <span className="field__hint">{counterpartText(item)}</span>
            </li>
          );
        })}
      </ul>
    </Panel>
  );
}
