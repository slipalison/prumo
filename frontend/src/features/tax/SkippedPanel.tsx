import type { Skipped } from "../../api/taxTypes";
import { Panel } from "../../components/Layout";
import { isoDay } from "../../lib/dates";
import { useMoney } from "../../lib/privacy";
import { skippedTitle } from "./taxStory";
import { SKIP_TEXT } from "./taxText";

/**
 * O que ficou fora da conta, com o motivo de cada item, aberto: é dado que muda
 * o DARF e a declaração, não método (recolher conta como tirar). O título diz
 * quantos; sem nada fora, ele mesmo diz isso.
 */
export function SkippedPanel({ skipped, subtitle }: Readonly<{ skipped: Skipped[]; subtitle: string }>) {
  const money = useMoney();
  return (
    <Panel title={skippedTitle(skipped.length)} subtitle={subtitle} className="tax-skipped-panel" compact>
      {skipped.length > 0 && (
        <ul className="tax-skipped" aria-label="Fora da conta">
          {skipped.map((item) => (
            <li key={`${item.subject}-${item.date ?? ""}-${item.reason}`}>
              <span>
                <strong>{item.subject}</strong>
                {item.date && <> · {isoDay(item.date, true)}</>}
                {item.amount !== null && <> · {money.brl(item.amount)}</>}
              </span>
              <span className="field__hint">{SKIP_TEXT[item.reason]}</span>
            </li>
          ))}
        </ul>
      )}
    </Panel>
  );
}
