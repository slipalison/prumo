import { motion } from "motion/react";
import { SPRING } from "../lib/motion";
import { useEntrance } from "../lib/useEntrance";

type LimitBarProps = {
  /** Onde a medida está (0–100). */
  current: number;
  /** O limite (0–100). */
  limit: number;
  /** Descrição para leitor de tela ("ITUB4: 31% da carteira, limite 15%"). */
  label: string;
};

/** A cor do preenchimento: cinza de contexto dentro do limite; vermelho só quando passa. */
function limitFill(current: number, limit: number): string {
  return current > limit ? "var(--danger)" : "var(--series-context)";
}

/**
 * A barra de um limite (Análise, Impostos): quanto a medida tem e, no fio, o
 * limite. A escala acompanha a maior das duas medidas, como a barra de classe.
 * Dentro do limite a barra é cinza (é contexto: nem bom nem ruim); passar dele
 * é dito em texto ao lado, e a barra vermelha só reforça. O fio do limite é a
 * referência neutra, na tinta do texto, sem o prumo dourado (esse é o da meta
 * de classe: um limite não é aonde se quer chegar).
 */
export function LimitBar({ current, limit, label }: Readonly<LimitBarProps>) {
  const scale = Math.min(Math.max(current, limit, 1) * 1.15, 100);
  const toWidth = (value: number) => `${Math.min((value / scale) * 100, 100)}%`;
  const enter = useEntrance();

  return (
    <div // NOSONAR: o <meter> nativo desenha a própria barra e não mostra filhos; aqui a barra tem preenchimento e o fio do limite
      className="class-bar limit-bar"
      role="meter"
      aria-label={label}
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={Number(current.toFixed(2))}
    >
      <div className="class-bar__track">
        <motion.div
          className="class-bar__fill"
          style={{ background: limitFill(current, limit) }}
          initial={enter({ width: "0%" })}
          animate={{ width: toWidth(current) }}
          transition={SPRING.value}
        />
        <span className="class-bar__target" style={{ left: toWidth(limit) }} aria-hidden="true" />
      </div>
    </div>
  );
}
