import type { CSSProperties } from "react";
import { GradeMark } from "./SealIcons";
import { scaleModel, type SegmentAccount } from "./stabilityStory";
import "./seal.css";

const at = (percent: number): CSSProperties => ({ "--at": `${percent}%` }) as CSSProperties;

/**
 * A régua do segmento: em que parte dos anos a operação das empresas dele deu
 * prejuízo, entre metade da média da bolsa e a média. É o desenho da
 * `BandScale`, com a linha neutra de cada nota no lugar do ícone de estado. A
 * empresa não entra: os cortes do histórico são outros. O desenho é reforço: a
 * frase inteira vai na legenda, para o leitor de tela.
 */
export function GradeScale({ account }: Readonly<{ account: SegmentAccount }>) {
  const { zones, ticks, marker, summary } = scaleModel(account);
  return (
    <figure className="band-scale">
      <figcaption className="sr-only">{summary}</figcaption>
      <span className="band-scale__marker chart-fade" style={at(marker.at)} data-beyond={marker.beyond || undefined} aria-hidden="true">
        <span className="band-scale__pin" />
      </span>
      <span className="band-scale__track" aria-hidden="true">
        {zones.map((zone) => (
          <span key={zone.grade} className="band-scale__band" data-here={zone.here || undefined} style={{ flexGrow: zone.to - zone.from }}>
            <GradeMark grade={zone.grade} size={14} />
          </span>
        ))}
      </span>
      <span className="band-scale__ticks" aria-hidden="true">
        {ticks.map((tick) => (
          <span key={tick.text} className="band-scale__tick" style={at(tick.at)} data-side={tick.side}>
            {tick.text}
          </span>
        ))}
      </span>
    </figure>
  );
}
