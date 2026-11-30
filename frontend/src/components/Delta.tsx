import type { ReactNode } from "react";
import { cx } from "../lib/cx";
import { direction, relationWord, tone, type Better } from "../lib/story";

type DeltaProps = {
  /** A diferença contra a referência, com sinal (na unidade de `format`). `null`: sem como comparar. */
  value: number | null;
  /** Escreve o módulo da diferença: "0,65%", "4,0 p.p.", "R$ 120,00". */
  format: (magnitude: number) => string;
  /** A referência, com a preposição: "do CDI", "da meta", "de outubro". */
  reference: string;
  /** Para que lado a diferença é boa (o tom). Padrão: subir é bom. */
  better?: Better;
  /** Abaixo disto (em módulo) não há diferença. */
  epsilon?: number;
  /** A frase quando não há diferença. Padrão: "no mesmo nível <referência>". */
  equal?: string;
  /** Sem como comparar (`value` nulo). Padrão: nada. */
  missing?: ReactNode;
  /** Um complemento depois da comparação, como "(96% do CDI)". */
  note?: ReactNode;
  /**
   * Valor em reais com o olho fechado: sai só a máscara de `format`, sem seta,
   * sem "acima/abaixo" e sem cor (o sentido também é informação).
   */
  hidden?: boolean;
  className?: string;
};

/**
 * Um número com a comparação e a direção (docs/design.md, "Gráficos e
 * números"): "▼ 0,65% abaixo do CDI". A seta e a palavra dizem o sentido; a
 * cor, pelo lado bom (`better`), só reforça. A seta é desenho: o leitor de
 * tela ouve a frase.
 */
export function Delta({
  value,
  format,
  reference,
  better = "up",
  epsilon = 0.005,
  equal,
  missing = null,
  note,
  hidden = false,
  className,
}: Readonly<DeltaProps>) {
  if (value === null || !Number.isFinite(value)) return missing === null ? null : <span className={cx("delta", className)}>{missing}</span>;
  if (hidden) {
    return <span className={cx("delta delta--neutral", className)}>{format(Math.abs(value))}</span>;
  }
  const dir = direction(value, epsilon);
  const text = dir === "flat" ? (equal ?? `no mesmo nível ${reference}`) : `${format(Math.abs(value))} ${relationWord(dir)} ${reference}`;
  return (
    <span className={cx("delta", `delta--${tone(dir, better)}`, className)}>
      {dir !== "flat" && (
        <span className="delta__arrow" aria-hidden="true">
          {dir === "up" ? "▲" : "▼"}
        </span>
      )}
      {text}
      {note && <> {note}</>}
    </span>
  );
}
