import { useId, useRef, useState } from "react";
import type { ContributionByAsset, ContributionByClass, ContributionByPortfolio, ContributionFilters, ContributionsOverview } from "../../api/contributionsTypes";
import type { AssetClass } from "../../api/types";
import { AssetIcon } from "../../components/AssetIcon";
import { Donut } from "../../components/Donut";
import { IconCheck } from "../../components/icons";
import { Panel } from "../../components/Layout";
import { Segmented } from "../../components/Segmented";
import { SortBar } from "../../components/SortBar";
import { SortCaption } from "../../components/SortCaption";
import { SortTh } from "../../components/SortTh";
import { classColor, CLASS_META } from "../../lib/assetClasses";
import { cx } from "../../lib/cx";
import { isoDay, isoMonthLabel } from "../../lib/dates";
import { formatPercent, plural } from "../../lib/format";
import type { Money } from "../../lib/money";
import { staggerIndex } from "../../lib/motion";
import { useMoney } from "../../lib/privacy";
import { orderKey, sortRows, type SortSpec } from "../../lib/sort";
import { useReorderGlide } from "../../lib/useReorderGlide";
import { useSort } from "../../lib/useSort";
import { useViewChoice } from "../../lib/viewChoice";
import { destinationTitle, periodPhrase } from "./contributionsStory";

type Cut = "class" | "asset" | "portfolio";
type View = "bars" | "donut";

const VIEWS = [
  { id: "bars", label: "Barras" },
  { id: "donut", label: "Rosca" },
] as const;
const VIEW_IDS: readonly View[] = ["bars", "donut"];

/** Uma linha do explorador, de qualquer recorte. */
type Row = {
  key: string;
  name: string;
  /** O filtro que a linha liga (o ativo pelo símbolo ou, sem símbolo, pelo id); nada na carteira. */
  filter: Partial<ContributionFilters> | null;
  color: string;
  icon: { symbol: string | null; name: string; assetClass: AssetClass } | null;
  bought: number;
  share: number;
  contributions: number;
  mean: number | null;
  last: string | null;
  quantity: number | null;
  unitFraction: boolean;
  averagePrice: number | null;
};

/** A rosca junta o fim em "Outros" (a tabela traz todos). */
const DONUT_SLICES = 7;

function classRow(c: ContributionByClass): Row {
  return {
    key: c.asset_class,
    name: CLASS_META[c.asset_class].label,
    filter: { asset_class: c.asset_class, symbol: undefined, asset_id: undefined },
    color: classColor(c.asset_class),
    icon: null,
    bought: c.bought,
    share: c.share,
    contributions: c.contributions,
    mean: c.mean,
    last: c.last,
    quantity: null,
    unitFraction: false,
    averagePrice: null,
  };
}

/** O filtro do ativo: pelo símbolo (que em "Todas" junta as carteiras) ou, sem símbolo, pelo id. */
function assetFilter(a: ContributionByAsset): Partial<ContributionFilters> | null {
  if (a.symbol) return { symbol: a.symbol, asset_id: undefined };
  return a.asset_id ? { asset_id: a.asset_id, symbol: undefined } : null;
}

function assetRow(a: ContributionByAsset, index: number): Row {
  return {
    key: a.symbol ?? a.asset_id ?? a.display_name,
    name: a.symbol ?? a.display_name,
    filter: assetFilter(a),
    color: `var(--cat-${(index % DONUT_SLICES) + 1})`,
    icon: { symbol: a.symbol, name: a.display_name, assetClass: a.asset_class },
    bought: a.bought,
    share: a.share,
    contributions: a.contributions,
    mean: a.mean,
    last: a.last,
    quantity: a.quantity,
    unitFraction: a.unit === "fraction",
    averagePrice: a.purchase_average_price,
  };
}

function portfolioRow(p: ContributionByPortfolio, name: string, color: string): Row {
  return {
    key: p.portfolio_id,
    name,
    filter: null,
    color,
    icon: null,
    bought: p.bought,
    share: p.share,
    contributions: p.contributions,
    mean: p.mean,
    last: p.last,
    quantity: null,
    unitFraction: false,
    averagePrice: null,
  };
}

const SORT_FIELDS = {
  name: { key: "name", label: "Nome", kind: "text", value: (r: Row) => r.name },
  bought: { key: "bought", label: "Aportado", kind: "number", value: (r: Row) => r.bought },
  share: { key: "share", label: "% do aportado", kind: "number", value: (r: Row) => r.share },
  contributions: { key: "contributions", label: "Aportes", kind: "number", value: (r: Row) => r.contributions },
  mean: { key: "mean", label: "Por aporte, em média", kind: "number", value: (r: Row) => r.mean },
  last: { key: "last", label: "Última compra", kind: "date", value: (r: Row) => r.last },
  quantity: { key: "quantity", label: "Quantidade comprada", kind: "number", value: (r: Row) => r.quantity },
  averagePrice: { key: "averagePrice", label: "Preço médio das compras", kind: "number", value: (r: Row) => r.averagePrice },
} as const;

function specOf(cut: Cut): SortSpec<Row> {
  const base = [SORT_FIELDS.name, SORT_FIELDS.bought, SORT_FIELDS.share, SORT_FIELDS.contributions, SORT_FIELDS.mean, SORT_FIELDS.last];
  return {
    id: "aportes.destino",
    defaultIs: { by: "bought", dir: "desc" },
    fields: cut === "asset" ? [...base, SORT_FIELDS.quantity, SORT_FIELDS.averagePrice] : base,
  };
}

type DestinationProps = {
  overview: ContributionsOverview;
  filters: ContributionFilters;
  onFilter: (patch: Partial<ContributionFilters>) => void;
  portfolios: { names: (id: string) => string; colorOf: (id: string) => string } | null;
};

function rowsOf(overview: ContributionsOverview, cut: Cut, portfolios: DestinationProps["portfolios"]): Row[] {
  if (cut === "asset") return overview.by_asset.map((asset, index) => assetRow(asset, index));
  if (cut === "portfolio" && portfolios) {
    return (overview.by_portfolio ?? []).map((p) => portfolioRow(p, portfolios.names(p.portfolio_id), portfolios.colorOf(p.portfolio_id)));
  }
  return overview.by_class.map(classRow);
}

function isSelected(row: Row, filters: ContributionFilters, cut: Cut): boolean {
  if (cut === "class") return filters.asset_class === row.key && !filters.symbol && !filters.asset_id;
  if (cut !== "asset") return false;
  if (filters.symbol) return filters.symbol === row.filter?.symbol;
  return Boolean(filters.asset_id) && filters.asset_id === row.filter?.asset_id;
}

/**
 * Para onde foi (proposta § 4.5): o explorador da página, no padrão de "Quem
 * pagou" da Renda. Não segue os filtros de classe e ativo (é dele que eles
 * saem); tocar numa linha liga o filtro da página inteira, e as outras linhas
 * continuam à vista. Barras (a barra de 0 a 100% do aportado) ou Rosca (a
 * tabela vira a legenda); a tabela traz todos os nomes, sem "Outros".
 */
export function DestinationPanel({ overview, filters, onFilter, portfolios }: Readonly<DestinationProps>) {
  const money = useMoney();
  const ids = { cut: useId(), view: useId() };
  const [cut, setCut] = useState<Cut>("class");
  const [view, setView] = useViewChoice<View>("aportes.destino", VIEW_IDS, "bars");
  const active: Cut = cut === "portfolio" && !portfolios ? "class" : cut;
  const spec = specOf(active);
  const all = rowsOf(overview, active, portfolios);
  const sort = useSort(spec, { count: all.length });
  const rows = sortRows(all, spec, sort.state);
  const body = useRef<HTMLTableSectionElement>(null);
  useReorderGlide(body, sort.enabled ? spec.id : "", `${active}:${orderKey(sort.state)}#${rows.map((r) => r.key).join(",")}`);
  const cuts = [
    { id: "class", label: "Classe" },
    { id: "asset", label: "Ativo" },
    ...(portfolios ? [{ id: "portfolio", label: "Carteira" }] : []),
  ] as const;
  const when = periodPhrase(overview);
  const donut = view === "donut";
  const cutWord = { class: "classe", asset: "ativo", portfolio: "carteira" }[active];
  const pick = (row: Row) => {
    if (!row.filter) return;
    onFilter(isSelected(row, filters, active) ? { asset_class: undefined, symbol: undefined, asset_id: undefined } : row.filter);
  };

  return (
    <Panel
      title={destinationTitle(all, when)}
      subtitle={`Compras por ${cutWord}, de ${isoMonthLabel(overview.period.from)} a ${isoMonthLabel(overview.period.to)}; o filtro de classe e ativo sai daqui`}
      className="contrib-dest"
      info="Quanto cada classe, ativo ou carteira recebeu das compras do período, a parte de cada um no aportado e em quantos aportes entrou. Segue o período, a origem e o valor do aporte, mas não os filtros de classe e ativo: tocar numa linha liga esse filtro na página inteira, e tocar de novo desliga. O preço médio das compras é o do período, em reais com o câmbio de cada compra; não é o preço médio da posição."
      infoLabel="Como explorar Para onde foi"
    >
      <div className="contrib-controls">
        <fieldset aria-labelledby={ids.cut} className="contrib-controls__group">
          <span id={ids.cut} className="contrib-controls__label">
            Ver por
          </span>
          <Segmented label="Ver por" options={cuts} value={active} onChange={(next) => setCut(next as Cut)} className="contrib-segmented" />
        </fieldset>
        <fieldset aria-labelledby={ids.view} className="contrib-controls__group">
          <span id={ids.view} className="contrib-controls__label">
            Ver como
          </span>
          <Segmented label="Visão de Para onde foi" options={VIEWS} value={view} onChange={setView} className="contrib-segmented" />
        </fieldset>
      </div>
      {all.length === 0 && <p className="field__hint">Nenhum aporte nesse período.</p>}
      {all.length > 0 && donut && <DestinationDonut rows={rows} label={`${destinationTitle(all, when)}.`} money={money} />}
      {all.length > 0 && (
        <div className="contrib-dest__list">
          <SortBar sort={sort} />
          <table className={cx("contrib-dest__table", active === "asset" && "is-asset")}>
            <SortCaption sort={sort}>{`O que cada ${cutWord} recebeu, ${when}`}</SortCaption>
            <thead>
              <tr>
                <SortTh sort={sort} by="name" label={cutWord.charAt(0).toUpperCase() + cutWord.slice(1)} />
                <SortTh sort={sort} by="bought" label="Aportado" align="end" />
                <SortTh sort={sort} by="share" label="% do aportado" align="end" className="contrib-dest__share-head" />
                <SortTh sort={sort} by="contributions" label="Aportes" align="end" className="contrib-dest__more" />
                <SortTh sort={sort} by="mean" label="Por aporte, em média" align="end" className="contrib-dest__more" />
                <SortTh sort={sort} by="last" label="Última compra" align="end" className="contrib-dest__more" />
                {active === "asset" && <SortTh sort={sort} by="quantity" label="Quantidade comprada" align="end" className="contrib-dest__more" />}
                {active === "asset" && <SortTh sort={sort} by="averagePrice" label="Preço médio das compras" align="end" className="contrib-dest__more" />}
              </tr>
            </thead>
            <tbody ref={body}>
              {rows.map((row, index) => (
                <DestinationRow key={row.key} row={row} index={index} selected={isSelected(row, filters, active)} donut={donut} asset={active === "asset"} onPick={pick} />
              ))}
            </tbody>
          </table>
        </div>
      )}
    </Panel>
  );
}

type RowProps = { row: Row; index: number; selected: boolean; donut: boolean; asset: boolean; onPick: (row: Row) => void };

function DestinationRow({ row, index, selected, donut, asset, onPick }: Readonly<RowProps>) {
  const money = useMoney();
  const name = (
    <>
      {donut && <span className="dot" style={{ background: row.color }} aria-hidden="true" />}
      {!donut && !row.icon && <span className="dot" style={{ background: row.color }} aria-hidden="true" />}
      {row.icon && <AssetIcon size="sm" symbol={row.icon.symbol} name={row.icon.name} assetClass={row.icon.assetClass} />}
      <span className="contrib-dest__name">{row.name}</span>
      {selected && <IconCheck aria-hidden="true" width={14} height={14} className="contrib-dest__check" />}
    </>
  );
  return (
    <tr data-key={row.key} className={cx(selected && "is-selected", row.filter && "is-pickable")}>
      <th scope="row">
        {row.filter ? (
          <button type="button" className="contrib-dest__pick" aria-pressed={selected} onClick={() => onPick(row)}>
            {name}
          </button>
        ) : (
          <span className="contrib-dest__label">{name}</span>
        )}
      </th>
      <td className="is-end contrib-dest__value">
        <strong>{money.brl(row.bought)}</strong>
      </td>
      <td className="is-end contrib-dest__share">
        {!donut && (
          <span className="contrib-dest__bar" aria-hidden="true">
            <span className="contrib-dest__bar-fill chart-grow-x" style={{ width: `${Math.min(Math.max(row.share, 0), 100)}%`, ...staggerIndex(index) }} />
          </span>
        )}
        {formatPercent(row.share)}
      </td>
      <td className="is-end contrib-dest__more" data-label="Aportes">
        {row.contributions} <span className="contrib-dest__unit">{plural(row.contributions, ["aporte", "aportes"])}</span>
      </td>
      <td className="is-end contrib-dest__more" data-label="Por aporte">
        {row.mean === null ? "—" : money.brl(row.mean)}
        <span className="contrib-dest__unit"> por aporte</span>
      </td>
      <td className="is-end contrib-dest__more" data-label="Última compra">
        <span className="contrib-dest__unit">última </span>
        {row.last ? isoDay(row.last, true) : "—"}
      </td>
      {asset && <AssetCells row={row} money={money} />}
    </tr>
  );
}

function AssetCells({ row, money }: Readonly<{ row: Row; money: Money }>) {
  return (
    <>
      <td className="is-end contrib-dest__more" data-label="Quantidade comprada">
        {row.quantity === null ? "—" : money.quantity(row.quantity, row.unitFraction)}
        <span className="contrib-dest__unit"> comprados</span>
      </td>
      <td className="is-end contrib-dest__more" data-label="Preço médio das compras">
        <span className="contrib-dest__unit">preço médio das compras </span>
        {row.averagePrice === null ? "—" : money.brl(row.averagePrice)}
      </td>
    </>
  );
}

/** A rosca: as maiores fatias, o resto junto em "Outros N"; no centro, o aportado. */
function DestinationDonut({ rows, label, money }: Readonly<{ rows: readonly Row[]; label: string; money: Money }>) {
  const byValue = [...rows].sort((a, b) => b.bought - a.bought);
  const head = byValue.slice(0, DONUT_SLICES);
  const rest = byValue.slice(DONUT_SLICES);
  const segments = head.map((r) => ({ key: r.key, value: r.bought, color: r.color, label: r.name }));
  if (rest.length > 0) {
    segments.push({ key: "others", value: rest.reduce((s, r) => s + r.bought, 0), color: "var(--cat-other)", label: `Outros ${rest.length}` });
  }
  const total = rows.reduce((s, r) => s + r.bought, 0);
  const shares = segments.map((s) => `${s.label} ${formatPercent(total > 0 ? (s.value / total) * 100 : 0)}`).join(", ");
  return (
    <div className="contrib-dest__donut">
      <Donut segments={segments} label={`${label} ${shares}`} size={184} thickness={16}>
        <span className="donut__caption">Aportado</span>
        <strong className="donut__number donut__number--sm">{money.compact(total)}</strong>
      </Donut>
    </div>
  );
}
