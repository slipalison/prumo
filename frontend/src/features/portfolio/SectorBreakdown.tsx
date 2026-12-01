import { motion } from "motion/react";
import { useState } from "react";
import type { Asset, AssetClass } from "../../api/types";
import { Donut } from "../../components/Donut";
import { Panel } from "../../components/Layout";
import { Segmented, type SegmentedOption } from "../../components/Segmented";
import { CLASS_META } from "../../lib/assetClasses";
import { cx } from "../../lib/cx";
import { formatPercent, plural } from "../../lib/format";
import { chartGrow } from "../../lib/motion";
import { sectorHeading, sectorSlices, type SectorSlice } from "../../lib/sectors";
import { useViewChoice } from "../../lib/viewChoice";
import { sectorSubtitle, sectorTitle } from "./portfolioStory";

type SectorBreakdownProps = { assetClass: AssetClass; assets: Asset[] };

type SectorView = "bars" | "donut";
const VIEWS: readonly SegmentedOption<SectorView>[] = [
  { id: "bars", label: "Barras" },
  { id: "donut", label: "Rosca" },
];

const SOURCE_NAME: Partial<Record<AssetClass, string>> = {
  br_stocks: "a B3",
  br_reits: "a CVM",
};

/**
 * Barras horizontais, da maior parte para a menor: cinza, com o maior setor (o
 * do título) em dourado. "Outros setores" e "Sem setor" ficam no fim, em
 * cinza. O nome e a parte estão escritos na linha; a barra é só desenho.
 */
function SectorBars({ slices, label }: Readonly<{ slices: SectorSlice[]; label: string }>) {
  const max = Math.max(...slices.map((s) => s.percent), 1);
  const focus = slices.find((s) => s.kind === "sector")?.key;
  return (
    <ul className="sector-bars" aria-label={label}>
      {slices.map((slice, index) => (
        <li key={slice.key} className={`sector-bars__row${slice.key === focus ? " is-focus" : ""}`}>
          <span className="sector-bars__name">{slice.label}</span>
          <span className="sector-bars__track" aria-hidden="true">
            <motion.span
              className="sector-bars__bar"
              style={{ width: `${(slice.percent / max) * 100}%` }}
              initial={{ scaleX: 0 }}
              animate={{ scaleX: 1 }}
              transition={chartGrow(index)}
            />
          </span>
          <span className="sector-bars__value">{formatPercent(slice.percent)}</span>
        </li>
      ))}
    </ul>
  );
}

/** A rosca com a lista ao lado: o nome e a fatia sempre escritos, a cor só ajuda a achar; apontar a linha destaca a fatia. */
function SectorDonut({ slices, assetClass, label }: Readonly<{ slices: SectorSlice[]; assetClass: AssetClass; label: string }>) {
  const [active, setActive] = useState<string | null>(null);
  const sectorCount = slices.filter((s) => s.kind === "sector").length;
  const shares = slices.map((s) => `${s.label} ${formatPercent(s.percent)}`).join(", ");
  return (
    <div className="sector-breakdown__body">
      <Donut
        size={104}
        thickness={12}
        label={`${label}: ${shares}`}
        active={active}
        segments={slices.map((s) => ({ key: s.key, value: s.value, color: s.color, label: s.label }))}
      >
        <strong className="donut__number donut__number--sm">{sectorCount}</strong>
        <span className="donut__caption">
          {assetClass === "br_reits" ? plural(sectorCount, ["tipo", "tipos"]) : plural(sectorCount, ["setor", "setores"])}
        </span>
      </Donut>
      <ul className="sector-legend" onPointerLeave={() => setActive(null)}>
        {slices.map((slice) => (
          <li key={slice.key} className={cx("sector-legend__item", active === slice.key && "is-active")} onPointerEnter={() => setActive(slice.key)}>
            <span className="sector-legend__dot" style={{ background: slice.color }} aria-hidden="true" />
            <span className="sector-legend__name">{slice.label}</span>
            <span className="sector-legend__value">{formatPercent(slice.percent)}</span>
          </li>
        ))}
      </ul>
    </div>
  );
}

/**
 * Por setor (Ações Nacionais) ou por tipo de fundo (FIIs), no painel lateral
 * da Carteira. O título é a conclusão ("Tijolo é 55,4% dos Fundos
 * Imobiliários"); a visão principal são as barras ordenadas e a rosca é a
 * outra forma do mesmo dado, no seletor do cabeçalho (a escolha fica
 * lembrada). Com um setor só, não há o que comparar: fica só a frase.
 */
export function SectorBreakdown({ assetClass, assets }: Readonly<SectorBreakdownProps>) {
  const [view, setView] = useViewChoice<SectorView>("carteira.setores", ["bars", "donut"], "bars");
  const slices = sectorSlices(assets, assetClass);
  if (slices.length === 0) return null;

  const heading = sectorHeading(assetClass);
  const classLabel = CLASS_META[assetClass].label;
  const region = `${heading} em ${classLabel}`;
  const title = sectorTitle(slices, assetClass);

  if (!title) {
    return (
      <Panel compact className="sector-breakdown" aria-label={region}>
        <p className="field__hint">
          Setor indisponível por enquanto: {SOURCE_NAME[assetClass]} ainda não respondeu. O Prumo tenta de novo sozinho.
        </p>
      </Panel>
    );
  }

  if (slices.length === 1) {
    // Um setor só (100%): a frase diz tudo, sem desenho.
    return <Panel compact className="sector-breakdown sector-breakdown--single" title={title} />;
  }

  return (
    <Panel
      className="sector-breakdown"
      title={title}
      subtitle={sectorSubtitle(assetClass)}
      actions={<Segmented label={`Ver ${heading.toLowerCase()} como`} options={VIEWS} value={view} onChange={setView} />}
    >
      {view === "bars" ? (
        <SectorBars slices={slices} label={region} />
      ) : (
        <SectorDonut slices={slices} assetClass={assetClass} label={region} />
      )}
    </Panel>
  );
}
