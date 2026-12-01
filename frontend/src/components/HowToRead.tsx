import type { ReactNode } from "react";
import { useHowToRead } from "../lib/howToRead";
import { cx } from "../lib/cx";

type HowToReadProps = {
  /** O que a análise mede, em uma frase, sem sigla solta. */
  measures: ReactNode;
  /** Como ler a escala: o que quer dizer mais, menos, perto de zero, acima de um. */
  scale: ReactNode;
  /**
   * O que o número da pessoa significa, em linguagem comum e com a comparação
   * ("oscilou menos da metade do Ibovespa"). Vem de uma função pura testada da
   * tela (`features/<área>/<área>Story.ts`). Sem dado, fica de fora.
   */
  yours?: ReactNode;
  className?: string;
};

/**
 * O "como ler" de uma análise (docs/design.md, "Como ler"): três linhas
 * curtas, sempre na mesma ordem e com os mesmos rótulos, embaixo do gráfico ou
 * do número. "O seu número" fica sempre à vista; "O que mede" e "Como ler"
 * somem quando a pessoa desliga as explicações (`HowToReadToggle`), e
 * continuam no ⓘ do painel.
 *
 * Nunca conselho: diz o que a medida é e o que o número quer dizer, não o que
 * fazer com o dinheiro.
 */
export function HowToRead({ measures, scale, yours, className }: Readonly<HowToReadProps>) {
  const [shown] = useHowToRead();
  if (!shown && yours === undefined) return null;
  return (
    <dl className={cx("how-to-read", className)}>
      {yours !== undefined && (
        <div className="how-to-read__row how-to-read__row--yours">
          <dt>O seu número</dt>
          <dd>{yours}</dd>
        </div>
      )}
      {shown && (
        <>
          <div className="how-to-read__row how-to-read__row--explain">
            <dt>O que mede</dt>
            <dd>{measures}</dd>
          </div>
          <div className="how-to-read__row how-to-read__row--explain">
            <dt>Como ler</dt>
            <dd>{scale}</dd>
          </div>
        </>
      )}
    </dl>
  );
}

/**
 * O interruptor das explicações, um por tela de análise (nas ações do
 * cabeçalho) e na página Glossário: liga e desliga "O que mede" e "Como ler" em
 * todas as telas, e a escolha é lembrada. Neutro (não é dinheiro nem a ação
 * principal da tela); o estado está na chave desenhada antes do nome
 * (`aria-pressed` no CSS).
 */
export function HowToReadToggle({ className }: Readonly<{ className?: string }>) {
  const [shown, setShown] = useHowToRead();
  return (
    <button type="button" className={cx("chip how-to-read-toggle", className)} aria-pressed={shown} onClick={() => setShown(!shown)}>
      Como ler
    </button>
  );
}
