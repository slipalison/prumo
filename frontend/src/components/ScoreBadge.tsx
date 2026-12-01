import { AnimatePresence, motion } from "motion/react";
import { cx } from "../lib/cx";
import { formatScore } from "../lib/format";
import { SPRING } from "../lib/motion";

type ScoreBadgeProps = {
  score: number;
  /** `false` para o ativo nunca avaliado: mostra "—" ("sem nota"), não um 0 que receberia. */
  rated?: boolean;
  size?: "sm" | "lg";
};

/**
 * A faixa da nota. Negativa fica na mesma tinta neutra do zero: o sinal
 * escrito ("−3") já diz o que é; vermelho seria juízo (docs/design.md).
 */
function scoreTier(score: number): "negative" | "zero" | "low" | "mid" | "high" {
  if (score < 0) return "negative";
  if (score === 0) return "zero";
  if (score <= 3) return "low";
  if (score <= 6) return "mid";
  return "high";
}

/** A nota do ativo. Muda virando, como placar. */
export function ScoreBadge({ score, rated = true, size = "sm" }: Readonly<ScoreBadgeProps>) {
  const text = rated ? formatScore(score) : "—";
  return (
    <span className={cx("score", `score--${rated ? scoreTier(score) : "zero"}`, `score--${size}`)}>
      <span className="sr-only">{rated ? "Nota " : "Sem nota"}</span>
      <AnimatePresence mode="popLayout" initial={false}>
        <motion.span
          key={text}
          aria-hidden={rated ? undefined : true}
          className="score__value"
          initial={{ rotateX: -90, opacity: 0 }}
          animate={{ rotateX: 0, opacity: 1 }}
          exit={{ rotateX: 90, opacity: 0 }}
          transition={SPRING.snappy}
        >
          {text}
        </motion.span>
      </AnimatePresence>
    </span>
  );
}
