import { motion } from "motion/react";
import { formatPercent, plural } from "../../lib/format";
import { SPRING, STAGGER } from "../../lib/motion";
import type { StateGroup, StateMeasure } from "./fundPropertiesStory";
import { formatArea } from "./fundPropertiesText";

type StateBarsProps = {
  groups: readonly StateGroup[];
  measure: StateMeasure;
  label: string;
};

/** O valor da linha: a parte da receita ou a quantidade de imóveis. */
function valueOf(group: StateGroup, measure: StateMeasure): number {
  return measure === "revenue" ? (group.revenue ?? 0) : group.count;
}

/**
 * Os imóveis agrupados por estado, em barras horizontais da maior para a menor:
 * cinza, com o maior (o do título) em dourado; o nome e o número estão escritos
 * na linha, a barra é só desenho. Os sem estado no endereço ficam no fim, em
 * cinza, com o nome dito: não somem. A barra mede a parte da receita quando o
 * fundo a informa de modo usável, e os imóveis quando não.
 */
export function StateBars({ groups, measure, label }: Readonly<StateBarsProps>) {
  const max = Math.max(...groups.map((g) => valueOf(g, measure)), Number.EPSILON);
  const focus = groups.find((g) => g.state !== null)?.key;
  return (
    <ul className="state-bars" aria-label={label}>
      {groups.map((group, index) => {
        const value = valueOf(group, measure);
        const count = `${group.count} ${plural(group.count, ["imóvel", "imóveis"])}`;
        const area = group.area === null ? null : formatArea(group.area);
        return (
          <li key={group.key} className={`state-bars__row${group.key === focus ? " is-focus" : ""}`}>
            <span className="state-bars__name">
              {group.label}
              {group.state !== null && <span className="state-bars__code"> ({group.state})</span>}
            </span>
            <span className="state-bars__track" aria-hidden="true">
              <motion.span
                className="state-bars__bar"
                style={{ width: `${(value / max) * 100}%` }}
                initial={{ scaleX: 0 }}
                animate={{ scaleX: 1 }}
                transition={{ ...SPRING.value, delay: index * STAGGER }}
              />
            </span>
            <span className="state-bars__value">{measure === "revenue" ? formatPercent(value * 100) : group.count}</span>
            <span className="state-bars__detail">
              {measure === "revenue" ? [count, area].filter(Boolean).join(" · ") : (area ?? "")}
            </span>
          </li>
        );
      })}
    </ul>
  );
}
