import { useMemo } from "react";
import type { Asset } from "../../api/types";
import { AssetLink } from "../../components/AssetLink";
import { Panel, StatStrip, type Stat } from "../../components/Layout";
import { Segmented, type SegmentedOption } from "../../components/Segmented";
import { formatSignedPercent } from "../../lib/format";
import { staggerIndex } from "../../lib/motion";
import { signedMoney, type Money } from "../../lib/money";
import { useMoney } from "../../lib/privacy";
import { useViewChoice } from "../../lib/viewChoice";
import { POSITIONS_RESULT_ID } from "./compositionLinks";
import { POSITIONS_SUBTITLE, positionsTitle, readPositions, type PositionCounts, type PositionResult } from "./allocationStory";
import "./history.css";

type SortBy = "percent" | "money";
const VIEWS: readonly SegmentedOption<SortBy>[] = [
  { id: "percent", label: "Em %" },
  { id: "money", label: "Em R$" },
];
const VIEW_IDS: readonly SortBy[] = ["percent", "money"];

/** Quantas posições cada lista mostra: as maiores variações, não a carteira inteira (cada linha da classe já tem a sua). */
const SHOWN = 5;

const INFO =
  "A variação de cada posição desde o preço médio: o valor de hoje contra o custo no livro de lançamentos (preço médio com as taxas). Posição sem preço médio não é lucro nem prejuízo: conta à parte, e a Carteira diz qual é. Ativo que você só cadastrou, sem ter comprado, não é posição. É um retrato do que aconteceu, sem recomendar nada.";

/** As contagens, só as que existem: lucro e prejuízo sempre; o resto, quando há. */
function countStats(counts: PositionCounts): Stat[] {
  const stats: Stat[] = [
    { id: "profit", label: "No lucro", value: counts.profit, detail: "posições" },
    { id: "loss", label: "No prejuízo", value: counts.loss, detail: "posições" },
  ];
  if (counts.flat > 0) stats.push({ id: "flat", label: "Sem variação", value: counts.flat, detail: "posições" });
  if (counts.noCost > 0) {
    stats.push({ id: "no-cost", label: "Sem preço médio", value: counts.noCost, detail: "fora da conta: falta o custo" });
  }
  if (counts.noPrice > 0) {
    stats.push({ id: "no-price", label: "Sem cotação", value: counts.noPrice, detail: "fora da conta: falta o preço de hoje" });
  }
  return stats;
}

/** A medida de ordem de cada visão: % ou R$. */
const metric = (by: SortBy) => (p: PositionResult) => (by === "percent" ? p.percent : p.gain);

type ListProps = { title: string; empty: string; rows: PositionResult[]; by: SortBy; scale: number; money: Money };

/** Uma lista de variações: o nome (o link do ativo), uma barra cinza do tamanho da variação e os dois números, com o sinal escrito. */
function Movers({ title, empty, rows, by, scale, money }: Readonly<ListProps>) {
  const value = metric(by);
  return (
    <section className="hist-movers" aria-label={title}>
      <h3 className="hist-movers__title">{title}</h3>
      {rows.length === 0 ? (
        <p className="field__hint">{empty}</p>
      ) : (
        <ol className="hist-movers__list">
          {rows.map((row, index) => {
            const main = by === "percent" ? formatSignedPercent(row.percent) : signedMoney(money, row.gain);
            const side = by === "percent" ? signedMoney(money, row.gain) : formatSignedPercent(row.percent);
            return (
              <li key={row.id} className="hist-movers__item asset-link-row">
                <span className="hist-movers__name">
                  <AssetLink asset={row.asset} />
                </span>
                <span className="hist-movers__bar" aria-hidden="true">
                  <span
                    className="hist-movers__fill chart-grow-x"
                    style={{ width: `${scale > 0 ? (Math.abs(value(row)) / scale) * 100 : 0}%`, ...staggerIndex(index) }}
                  />
                </span>
                <strong className="hist-movers__main">{main}</strong>
                <span className="hist-movers__side">{side}</span>
              </li>
            );
          })}
        </ol>
      )}
    </section>
  );
}

/**
 * "Posições no lucro e no prejuízo": quantas posições valem hoje mais (ou
 * menos) do que custaram, e as maiores variações desde o preço médio, em % e em
 * R$ (o seletor escolhe por qual a lista se ordena). Posição sem preço médio ou
 * sem cotação conta à parte, nunca como lucro ou prejuízo. Destaque neutro: o
 * sinal escrito diz o sentido, sem cor de "bom" ou "ruim". Informa; não recomenda.
 */
export function PositionsResultPanel({ assets }: Readonly<{ assets: readonly Asset[] }>) {
  const money = useMoney();
  const [by, setBy] = useViewChoice<SortBy>("carteira.posicoes", VIEW_IDS, "percent");
  const reading = useMemo(() => readPositions(assets), [assets]);
  const title = positionsTitle(reading.counts);
  if (!title) return null;

  const value = metric(by);
  const gains = reading.measured
    .filter((p) => p.percent >= 0.005)
    .sort((a, b) => value(b) - value(a))
    .slice(0, SHOWN);
  const losses = reading.measured
    .filter((p) => p.percent <= -0.005)
    .sort((a, b) => value(a) - value(b))
    .slice(0, SHOWN);
  const scale = Math.max(0, ...[...gains, ...losses].map((p) => Math.abs(value(p))));

  return (
    <Panel
      id={POSITIONS_RESULT_ID}
      tabIndex={-1}
      className="hist-panel jump-target"
      title={title}
      subtitle={POSITIONS_SUBTITLE}
      info={INFO}
      infoLabel="Sobre as posições no lucro e no prejuízo"
      actions={<Segmented label="Ordenar as variações por" options={VIEWS} value={by} onChange={setBy} />}
    >
      <StatStrip inset items={countStats(reading.counts)} />
      {/* Trocar % por R$ reordena as listas: elas montam de novo e as barras crescem outra vez. */}
      <div key={by} className="hist-movers-pair">
        <Movers title="Maiores ganhos" empty="Nenhuma posição no lucro." rows={gains} by={by} scale={scale} money={money} />
        <Movers title="Maiores perdas" empty="Nenhuma posição no prejuízo." rows={losses} by={by} scale={scale} money={money} />
      </div>
    </Panel>
  );
}
