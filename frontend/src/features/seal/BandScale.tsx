import type { CSSProperties } from "react";
import type { SealCriterion } from "../../api/sealTypes";
import { StateMark } from "./SealIcons";
import { bandModel, bandSummary, type BandModel } from "./sealStory";
import "./seal.css";

/** Abaixo disso (% do eixo) o ícone não cabe na faixa sem encostar nos limites. */
const ICON_MIN = 11;

/** Dois limites a menos disso (% do eixo) um do outro escreveriam um por cima do outro. */
const CLOSE = 14;

const at = (percent: number): CSSProperties => ({ "--at": `${percent}%` }) as CSSProperties;

/** Limites muito próximos: cada um escreve para o seu lado, sem encostar no vizinho. */
function tickSide(ticks: BandModel["ticks"], index: number): "start" | "end" | undefined {
  const [first, second] = ticks;
  if (!first || !second || second.at - first.at >= CLOSE) return undefined;
  return index === 0 ? "end" : "start";
}

/**
 * A régua de três faixas: onde o número do ativo cai entre os dois limites da
 * pessoa. O eixo começa no zero e vai até o dobro do limite maior; quem passa
 * disso encosta na ponta com uma seta. Só a faixa onde o ativo está ganha a
 * superfície clara e a cor no ícone: as outras duas são contexto. O desenho é só
 * reforço: a frase inteira vai na legenda, para o leitor de tela, e o número e
 * os limites estão escritos em volta.
 */
export function BandScale({ criterion }: Readonly<{ criterion: SealCriterion }>) {
  const model = bandModel(criterion);
  if (!model) return null;
  const { bands, ticks, marker } = model;
  return (
    <figure className="band-scale">
      <figcaption className="sr-only">{bandSummary(criterion)}</figcaption>
      <span className="band-scale__marker chart-fade" style={at(marker.at)} data-beyond={marker.beyond || undefined} aria-hidden="true">
        <span className="band-scale__pin" />
      </span>
      <span className="band-scale__track" aria-hidden="true">
        {bands.map((band) => (
          <span key={band.state} className="band-scale__band" data-here={band.state === criterion.state || undefined} style={{ flexGrow: band.to - band.from }}>
            {band.to - band.from >= ICON_MIN && <StateMark state={band.state} size={14} />}
          </span>
        ))}
      </span>
      <span className="band-scale__ticks" aria-hidden="true">
        {ticks.map((tick, index) => (
          <span key={`${tick.at}`} className="band-scale__tick" style={at(tick.at)} data-side={tickSide(ticks, index)}>
            {tick.text}
          </span>
        ))}
      </span>
    </figure>
  );
}
