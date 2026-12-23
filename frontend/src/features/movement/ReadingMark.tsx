import type { ReactNode } from "react";
import type { Reading } from "../../api/movementTypes";
import { Svg } from "../../components/icons";
import "./movement.css";

/*
 * O desenho de cada leitura, na grade de 24 do app. Quanto mais negócios, mais
 * cheio: um ponto solto, três pontos que ainda não se juntam, o disco inteiro.
 * Euforia e Pânico são o cheio com ponta, para cima e para baixo. O que não é
 * fora do comum é traço; o que não tem base, contorno vazio. Nove formas
 * diferentes em 14 px e em preto e branco: nenhuma depende de cor.
 */

const FULL = { fill: "currentColor", stroke: "none" } as const;

const SHAPE: Record<Reading, ReactNode> = {
  euphoria: <path d="M12 4 21 19.5H3Z" fill="currentColor" />,
  panic: <path d="M12 20 3 4.5h18Z" fill="currentColor" />,
  backed: <circle cx="12" cy="12" r="8.5" {...FULL} />,
  few_trades: (
    <>
      <circle cx="12" cy="6.4" r="3.4" {...FULL} />
      <circle cx="5.6" cy="17" r="3.4" {...FULL} />
      <circle cx="18.4" cy="17" r="3.4" {...FULL} />
    </>
  ),
  fragile: <circle cx="12" cy="12" r="3.7" {...FULL} />,
  // Dois traços lado a lado: o papel e o mercado, na mesma direção.
  with_market: <path d="M4 8.5h16M4 15.5h16" />,
  common: <path d="M4 12h16" />,
  no_reading: <circle cx="12" cy="12" r="8" />,
  no_trade: <circle cx="12" cy="12" r="8" strokeDasharray="3.1 5.277" />,
};

/** O desenho na grade de 24, para compor dentro de outro SVG (a linha dos 60 pregões). */
export function ReadingGlyph({ reading }: Readonly<{ reading: Reading }>) {
  return <>{SHAPE[reading]}</>;
}

export function ReadingMark({ reading, size = 14 }: Readonly<{ reading: Reading; size?: number }>) {
  return (
    <Svg width={size} height={size} strokeWidth="2.4" className="reading-mark" data-reading={reading}>
      {SHAPE[reading]}
    </Svg>
  );
}
