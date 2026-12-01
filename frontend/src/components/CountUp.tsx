import { animate, useMotionValue, useMotionValueEvent, useReducedMotion } from "motion/react";
import { useEffect, useState } from "react";
import { cx } from "../lib/cx";
import { useMoney } from "../lib/privacy";
import { CHART, EASE_OUT } from "../lib/motion";

type CountUpProps = {
  value: number;
  format?: (value: number) => string;
  className?: string;
};

/**
 * Onde um número que nasce começa a contar: perto do valor (92%), e não do
 * zero. Contar de R$ 0 a cada entrada na tela mostrava um patrimônio falso por
 * meio segundo; partindo de perto, só os últimos algarismos rolam.
 */
const BIRTH = 0.92;

/**
 * Os valores que algum número já mostrou nesta sessão: ao voltar a uma tela, o
 * número que não mudou nasce pronto, sem contar de novo. Guarda os últimos
 * `REMEMBER` (o preço ao vivo muda o patrimônio a cada poucos segundos).
 */
const REMEMBER = 200;
const seen = new Set<number>();

function remember(value: number): void {
  seen.delete(value);
  seen.add(value);
  if (seen.size > REMEMBER) {
    const oldest = seen.values().next().value;
    if (oldest !== undefined) seen.delete(oldest);
  }
}

/**
 * Número que conta até o valor sempre que ele muda. A contagem tem duração
 * fixa e curta (a do desenho de um gráfico, ~0,5 s, desacelerando): termina
 * junto com o gráfico ao lado e nunca fica arrastando os centavos depois que o
 * título do painel já diz o valor. Enquanto conta, o leitor de tela ouve só o
 * valor final — os intermediários ficam escondidos. Com os valores ocultos, o
 * formato padrão devolve a máscara: não há número para contar nem para o
 * leitor de tela ler.
 */
export function CountUp({ value, format, className }: Readonly<CountUpProps>) {
  const reduce = useReducedMotion();
  const money = useMoney();
  const [start] = useState(() => (reduce || seen.has(value) ? value : value * BIRTH));
  const motionValue = useMotionValue(start);
  // O estado é o número, não o texto: formatar na hora de desenhar mantém o
  // texto certo quando `format` ou a máscara mudam sem o número mudar.
  const [current, setCurrent] = useState(start);
  const show = format ?? money.brl;

  useMotionValueEvent(motionValue, "change", setCurrent);

  useEffect(() => {
    remember(value);
    if (reduce) {
      motionValue.set(value);
      setCurrent(value);
      return undefined;
    }
    const controls = animate(motionValue, value, { duration: CHART.draw, ease: EASE_OUT });
    return () => controls.stop();
  }, [value, reduce, motionValue]);

  const display = show(current);
  const final = show(value);
  const settled = display === final;

  return (
    <span className={cx("count-up", className)}>
      <span aria-hidden={settled ? undefined : true}>{display}</span>
      {!settled && <span className="sr-only">{final}</span>}
    </span>
  );
}
