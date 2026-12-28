import { useMemo, useState } from "react";
import type { Asset, AssetClass } from "../../api/types";
import { Panel } from "../../components/Layout";
import { ASSET_CLASSES, CLASS_META, classColor } from "../../lib/assetClasses";
import { assetHref, assetPage } from "../../lib/assetPage";
import { cx } from "../../lib/cx";
import { classDays, dayDirection, dayTotal, topMovers, type DayMover, type PricedMover } from "../../lib/panel";
import { formatPercent } from "../../lib/format";
import { useMoney } from "../../lib/privacy";
import { signedMoney } from "../../lib/money";
import { OwnMovements } from "../movement/OwnMovements";
import { DayChange } from "./DayChange";
import "./panel.css";

const SHOWN = 5;

/** O que o leitor de tela ouve na linha: "FORT3, Ações Nacionais, mais 3,1% no dia, abrir a página". */
function moverName(mover: PricedMover, showClass: boolean, asset: Asset): string {
  const change = `${mover.changePercent < 0 ? "menos" : "mais"} ${formatPercent(Math.abs(mover.changePercent))} no dia`;
  const target = assetPage(asset) === null ? "abrir a folha" : "abrir a página";
  return [mover.label, showClass ? CLASS_META[mover.assetClass].label : null, change, target].filter(Boolean).join(", ");
}

type MoverListProps = { title: string; movers: PricedMover[]; showClass: boolean; assets: ReadonlyMap<string, Asset> };

/** As altas ou as baixas. A linha inteira é o link: a página do ativo ou, para quem não tem página, a folha dele. */
function MoverList({ title, movers, showClass, assets }: Readonly<MoverListProps>) {
  return (
    <section className="movers" aria-label={title}>
      <h3 className="movers__title">{title}</h3>
      {movers.length === 0 ? (
        <p className="field__hint">Nenhum ativo {title === "Maiores altas" ? "em alta" : "em baixa"} agora.</p>
      ) : (
        <ol className="movers__list">
          {movers.map((m) => {
            const asset = assets.get(m.id);
            return (
              <li key={m.id} className="movers__item">
                {asset && (
                  <a className="movers__link" href={assetHref(asset)} aria-label={moverName(m, showClass, asset)}>
                    <span className="movers__name">
                      {showClass && <span className="dot" style={{ background: classColor(m.assetClass) }} aria-hidden="true" />}
                      {m.label}
                    </span>
                    <DayChange percent={m.changePercent} />
                  </a>
                )}
              </li>
            );
          })}
        </ol>
      )}
    </section>
  );
}

/**
 * "Altas e baixas de hoje": como o preço dos ativos andou contra o fechamento
 * anterior, por classe, com as maiores altas e baixas. Os `movers` vêm da tela
 * (`dayMovers`, calculado uma vez), os mesmos da coluna "No dia" da lista: os
 * dois números são sempre o mesmo. `ready` falso (referências carregando ou com
 * erro): o painel não aparece. Fica aberto na coluna ao
 * lado das classes (o total do dia já está no cartão "Resultado do dia" da
 * faixa, e não se repete aqui). A variação usa o preço ao vivo (a tela se
 * atualiza com o stream); o fechamento anterior vem da série diária. Cada linha
 * leva à página do ativo, ou à folha dele. Informa o
 * que aconteceu; não diz o que fazer. No fim, os ativos que se mexeram fora do
 * comum no último pregão lido (`OwnMovements`).
 */
export function TodayPanel({ assets, movers, ready }: Readonly<{ assets: readonly Asset[]; movers: DayMover[]; ready: boolean }>) {
  const money = useMoney();
  const byId = useMemo(() => new Map(assets.map((asset) => [asset.id, asset])), [assets]);
  const [filter, setFilter] = useState<AssetClass | null>(null);

  const byClass = useMemo(() => classDays(movers, ASSET_CLASSES), [movers]);
  const total = useMemo(() => dayTotal(movers), [movers]);
  // A classe escolhida some do tema se deixou de ter ativo medido.
  const active = filter !== null && byClass.some((c) => c.assetClass === filter) ? filter : null;
  const { gainers, losers } = useMemo(
    () => topMovers(active === null ? movers : movers.filter((m) => m.assetClass === active), SHOWN),
    [movers, active],
  );

  if (!ready) return null;

  return (
    <Panel
      title="Altas e baixas de hoje"
      className="today"
      info="Quanto o preço de cada ativo andou contra o fechamento do pregão anterior, no preço ao vivo. Fora do pregão, vale a última cotação contra o fechamento antes dela. O valor em reais é o que cada classe ganhou ou perdeu desde o fechamento: a compra feita depois dele conta a partir do preço pago, com as taxas, e a venda, até o preço de venda. Ativo com preço manual ou renda fixa por valor não entra. É um retrato do dia, não um sinal de compra ou venda."
      infoLabel="Sobre as altas e baixas de hoje"
    >
      {byClass.length === 0 || total === null ? (
        <p className="field__hint">Ainda sem fechamento anterior para medir o dia. Ele aparece depois do primeiro fechamento diário da carteira.</p>
      ) : (
        <div className="today__body">
          <ul className="today__classes" aria-label="Variação do dia por classe">
            {byClass.map((c) => {
              const direction = dayDirection(c.percent);
              return (
                <li key={c.assetClass}>
                  <button
                    type="button"
                    className={cx("today__class", active === c.assetClass && "is-active")}
                    style={{ ["--class-color" as string]: classColor(c.assetClass) }}
                    aria-pressed={active === c.assetClass}
                    onClick={() => setFilter(active === c.assetClass ? null : c.assetClass)}
                  >
                    <span className="today__class-name">
                      <span className="dot" style={{ background: "var(--class-color)" }} aria-hidden="true" />
                      {CLASS_META[c.assetClass].shortLabel}
                    </span>
                    <span className="today__class-numbers">
                      <DayChange percent={c.percent} direction={direction} />
                      <span className="today__class-money">{signedMoney(money, c.delta)}</span>
                    </span>
                  </button>
                </li>
              );
            })}
          </ul>
          <div className="today__movers">
            <MoverList title="Maiores altas" movers={gainers} showClass={active === null} assets={byId} />
            <MoverList title="Maiores baixas" movers={losers} showClass={active === null} assets={byId} />
          </div>
        </div>
      )}
      <OwnMovements />
    </Panel>
  );
}
