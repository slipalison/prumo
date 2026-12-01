import type { AssetRisk, Risk } from "../../api/riskTypes";
import { HowToRead } from "../../components/HowToRead";
import { Panel } from "../../components/Layout";
import { Term } from "../../components/Term";
import { cx } from "../../lib/cx";
import { formatPercent } from "../../lib/format";
import { staggerIndex } from "../../lib/motion";
import { usePointedAsset } from "./pointedAsset";
import { SHARES_HOW } from "./riskHowTo";
import { sharesReading, sharesTitle } from "./riskStory";

/**
 * As maiores partes do risco da carteira de hoje, em barras duplas: a parte
 * do risco (a mensagem, dourada) sobre o peso (cinza), na mesma escala; quem
 * tem a barra de cima maior que a de baixo pesa mais no risco do que na
 * carteira. A lista inteira está na tabela por ativo. É o primeiro painel da
 * página "de onde vem o risco": responde a pergunta dela.
 */
export function SharesPanel({ risk, top }: Readonly<{ risk: Risk; top: readonly AssetRisk[] }>) {
  const pointed = usePointedAsset();
  const largest = Math.max(...top.flatMap((a) => [a.risk_share_percent ?? 0, a.weight_percent]), 0);
  const width = (value: number) => `${largest > 0 ? Math.min(Math.max(value / largest, 0), 1) * 100 : 0}%`;
  return (
    <Panel
      title={sharesTitle(top)}
      subtitle={
        <>
          <Term>Parte do risco</Term> (a primeira barra) e peso (a segunda) dos {top.length > 1 ? `${top.length} ativos` : "ativos"}{" "}
          que mais pesam na oscilação da carteira de hoje
        </>
      }
      info="De onde vem a oscilação da carteira de hoje: peso × o quanto o ativo anda com a carteira, dividido pela oscilação dela. As partes de todos somam 100%; a lista inteira está na tabela por ativo."
      infoLabel="Como se calcula a parte do risco"
    >
      {top.length === 0 ? (
        <p className="field__hint">
          Aparecem com ativos que tenham histórico na janela inteira (pelo menos {risk.limits.min_common} pregões).
        </p>
      ) : (
        <ol className="risk-shares chart-marks">
          {top.map((asset, index) => {
            const share = asset.risk_share_percent ?? 0;
            return (
              <li
                key={asset.asset_id}
                className={cx("risk-shares__item chart-mark", pointed.key === asset.asset_id && "is-active")}
                onPointerEnter={() => pointed.set(asset.asset_id)}
                onPointerLeave={() => pointed.set(null)}
              >
                <span className="risk-shares__name">{asset.label}</span>
                <span className="risk-shares__bars" aria-hidden="true">
                  <span
                    className="risk-shares__bar risk-shares__bar--risk chart-grow-x"
                    style={{ width: width(share), ...staggerIndex(index * 2) }}
                  />
                  <span
                    className="risk-shares__bar risk-shares__bar--weight chart-grow-x"
                    style={{ width: width(asset.weight_percent), ...staggerIndex(index * 2 + 1) }}
                  />
                </span>
                <span className="risk-shares__values">
                  <strong>{formatPercent(share, 1)} do risco</strong>
                  <span>{formatPercent(asset.weight_percent, 1)} do peso</span>
                </span>
              </li>
            );
          })}
        </ol>
      )}
      <HowToRead yours={sharesReading(top) ?? undefined} measures={SHARES_HOW.measures} scale={SHARES_HOW.scale} />
    </Panel>
  );
}
