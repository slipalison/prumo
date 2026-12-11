import { useRef } from "react";
import type { Skipped } from "../../api/taxTypes";
import { Panel } from "../../components/Layout";
import { SortBar } from "../../components/SortBar";
import { isoDay } from "../../lib/dates";
import { useMoney } from "../../lib/privacy";
import { keyBySource } from "../../lib/rowKeys";
import { orderKey, sortRows } from "../../lib/sort";
import { useReorderGlide } from "../../lib/useReorderGlide";
import { useSort } from "../../lib/useSort";
import { skippedSort } from "./taxSort";
import { skippedTitle } from "./taxStory";
import { SKIP_TEXT } from "./taxText";

/** A mesma ordem no Imposto do mês e na Declaração: é a mesma lista em dois lugares. */
const SKIPPED_SORT = skippedSort("impostos.fora-da-conta", SKIP_TEXT);

/**
 * O que ficou fora da conta, com o motivo de cada item, aberto: é dado que muda
 * o DARF e a declaração, não método (recolher conta como tirar). O título diz
 * quantos; sem nada fora, ele mesmo diz isso. Ordena pelo assunto, pela data,
 * pelo valor ou pelo motivo; o padrão é a ordem da apuração.
 */
export function SkippedPanel({ skipped, subtitle }: Readonly<{ skipped: Skipped[]; subtitle: string }>) {
  const money = useMoney();
  const sort = useSort(SKIPPED_SORT, { count: skipped.length });
  const rows = sortRows(skipped, SKIPPED_SORT, sort.state);
  const skippedKey = keyBySource(skipped, (item) => `${item.subject}-${item.date ?? ""}-${item.reason}`);
  const list = useRef<HTMLUListElement>(null);
  useReorderGlide(list, sort.enabled ? SKIPPED_SORT.id : "", orderKey(sort.state));
  return (
    <Panel title={skippedTitle(skipped.length)} subtitle={subtitle} className="tax-skipped-panel" compact>
      {skipped.length > 0 && (
        <>
          <SortBar sort={sort} />
          <ul ref={list} className="tax-skipped" aria-label="Fora da conta">
            {rows.map((item) => {
              const key = skippedKey(item);
              return (
                <li key={key} data-key={key}>
                  <span>
                    <strong>{item.subject}</strong>
                    {item.date && <> · {isoDay(item.date, true)}</>}
                    {item.amount !== null && <> · {money.brl(item.amount)}</>}
                  </span>
                  <span className="field__hint">{SKIP_TEXT[item.reason]}</span>
                </li>
              );
            })}
          </ul>
        </>
      )}
    </Panel>
  );
}
