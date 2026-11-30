import { motion } from "motion/react";
import { CLASS_META } from "../../lib/assetClasses";
import { formatPercent } from "../../lib/format";
import { SPRING, STAGGER } from "../../lib/motion";
import { gapPhrase, isOnTarget, type ClassGap } from "./portfolioStory";

type GoalDistanceProps = {
  /** As classes já ordenadas da mais longe para a mais perto da meta (`classGaps`). */
  gaps: readonly ClassGap[];
};

/**
 * "Distância da meta": uma barra divergente por classe, a partir da meta (o
 * zero, a linha tracejada), para a direita quando a classe está acima e para a
 * esquerda quando está abaixo. Cinza por padrão; a classe mais longe (a do
 * título) em dourado. A distância vem escrita na ponta da linha ("34,8 p.p.
 * acima"), então a cor e o lado da barra nunca são a única pista; o leitor de
 * tela ouve a lista (nome, distância, a fatia e a meta) e a barra é só desenho.
 */
export function GoalDistance({ gaps }: Readonly<GoalDistanceProps>) {
  const low = Math.min(0, ...gaps.map((g) => g.gap));
  const high = Math.max(0, ...gaps.map((g) => g.gap));
  const span = high - low || 1;
  const at = (value: number) => ((value - low) / span) * 100;
  const zero = at(0);
  const focus = gaps[0] && !isOnTarget(gaps[0].gap) ? gaps[0].assetClass : null;

  return (
    <div className="goal-distance" style={{ ["--goal-zero" as string]: `${zero}%` }}>
      <div className="goal-distance__scale" aria-hidden="true">
        <span className="goal-distance__meta">meta</span>
      </div>
      <ul className="goal-distance__list" aria-label="Distância de cada classe até a meta">
        {gaps.map((g, index) => {
          const name = CLASS_META[g.assetClass].label;
          const left = Math.min(at(g.gap), zero);
          const width = Math.abs(at(g.gap) - zero);
          const onTarget = isOnTarget(g.gap);
          return (
            <li key={g.assetClass} className={`goal-distance__row${g.assetClass === focus ? " is-focus" : ""}${onTarget ? " is-on-target" : ""}`}>
              <span className="goal-distance__name">{name}</span>
              <span className="goal-distance__track" aria-hidden="true">
                <span className="goal-distance__zero" />
                {!onTarget && (
                  <motion.span
                    className="goal-distance__bar"
                    style={{ left: `${left}%`, width: `${width}%`, transformOrigin: g.gap > 0 ? "left" : "right" }}
                    initial={{ scaleX: 0 }}
                    animate={{ scaleX: 1 }}
                    transition={{ ...SPRING.value, delay: index * STAGGER }}
                  />
                )}
              </span>
              <span className="goal-distance__value">
                {gapPhrase(g.gap)}
                <span className="sr-only">
                  {" "}
                  ({formatPercent(g.current)} da carteira, meta {formatPercent(g.target)})
                </span>
              </span>
            </li>
          );
        })}
      </ul>
    </div>
  );
}
