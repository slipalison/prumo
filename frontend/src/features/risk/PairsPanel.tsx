import type { Risk } from "../../api/riskTypes";
import { HowToRead } from "../../components/HowToRead";
import { Panel } from "../../components/Layout";
import { Term } from "../../components/Term";
import { staggerIndex } from "../../lib/motion";
import { describeCoefficient, formatCoefficient, windowLabel } from "./riskFormat";
import { PAIRS_HOW } from "./riskHowTo";
import { namedPair, pairReading, pairsTitle, type Pair } from "./riskStory";

/** Quantos pares que mais andam juntos o painel lista (e a matriz contorna). */
export const PAIRS = 8;

/** Os pares que mais andam juntos, em texto (na matriz, com contorno). */
export function PairsPanel({ risk, pairs }: Readonly<{ risk: Risk; pairs: readonly Pair[] }>) {
  const byId = new Map(risk.assets.map((a) => [a.asset_id, a.label]));
  const first = namedPair(risk.assets, pairs[0]);
  return (
    <Panel
      title={pairsTitle(first)}
      subtitle={
        <>
          Os pares com a maior <Term>correlação</Term> em {windowLabel(risk.window)}
        </>
      }
      info="Os maiores valores da matriz de correlação, fora a diagonal: os ativos que mais subiram e caíram nos mesmos pregões da janela."
      infoLabel="De onde saem os pares"
    >
      {pairs.length === 0 ? (
        <p className="field__hint">
          Aparecem com dois ativos que tenham pelo menos {risk.limits.min_common} pregões em comum na janela.
        </p>
      ) : (
        <ol className="risk-list chart-marks">
          {pairs.map((pair, index) => (
            <li key={`${pair.a}-${pair.b}`} className="risk-list__item chart-mark chart-fade" style={staggerIndex(index)}>
              <span className="risk-list__name">
                {byId.get(pair.a)} e {byId.get(pair.b)}
              </span>
              <strong className="risk-list__value">{formatCoefficient(pair.value)}</strong>
              <span className="risk-list__note">{describeCoefficient(pair.value)}</span>
            </li>
          ))}
        </ol>
      )}
      <HowToRead yours={pairReading(first) ?? undefined} measures={PAIRS_HOW.measures} scale={PAIRS_HOW.scale} />
    </Panel>
  );
}
