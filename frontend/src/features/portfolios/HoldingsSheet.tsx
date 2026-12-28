import type { Asset, AssetPortfolioPart } from "../../api/types";
import { usePortfolioName, usePortfolioScope } from "../../app/portfolioScope";
import { DataTable, type DataColumn } from "../../components/DataTable";
import { Sheet } from "../../components/Sheet";
import { unitOf } from "../../lib/assetClasses";
import { formatPercent, plural } from "../../lib/format";
import type { Money } from "../../lib/money";
import { useMoney } from "../../lib/privacy";
import { assetName } from "../../lib/rating";
import { navigate } from "../../lib/route";
import type { SortSpec } from "../../lib/sort";
import { useSort, useStableOrder } from "../../lib/useSort";
import { AssetPageLine } from "../portfolio/AssetPageLink";
import { holdingShare } from "./portfoliosText";
import "./portfolios.css";

type HoldingsSheetProps = {
  /** A posição juntada de "Todas"; `null` fecha a folha. */
  asset: Asset | null;
  onClose: () => void;
};

/** A quantidade como a linha do ativo mostra; renda fixa por valor não tem quantidade. */
function quantityOf(asset: Asset, holding: AssetPortfolioPart, money: Money): string {
  const unit = unitOf(asset.asset_class, asset.listed_on_b3, asset.treasury);
  if (unit === "value") return "—";
  return money.quantity(holding.quantity, unit === "fraction");
}

/**
 * A ordem da quebra por carteira (docs/design.md, "Ordenar tabelas e listas"):
 * por padrão, a das carteiras (a do seletor do topo). A quantidade de renda
 * fixa por valor não existe ("—") e vai para o fim.
 */
function holdingsSortSpec(asset: Asset | null, nameOf: (h: AssetPortfolioPart) => string, total: number): SortSpec<AssetPortfolioPart> {
  const byValue = asset !== null && unitOf(asset.asset_class, asset.listed_on_b3, asset.treasury) === "value";
  return {
    id: "carteira.por-carteira",
    defaultLabel: "na ordem das carteiras",
    fields: [
      { key: "portfolio", label: "Carteira", kind: "text", value: nameOf },
      { key: "quantity", label: "Quantidade", kind: "number", value: (h) => (byValue ? null : h.quantity) },
      { key: "value", label: "Valor", kind: "number", value: (h) => h.current_value },
      { key: "share", label: "Fatia", kind: "number", value: (h) => holdingShare(h, total) },
      { key: "average", label: "Preço médio", kind: "number", value: (h) => h.average_price },
    ],
  };
}

/**
 * Em "Todas", tocar num ativo abre a quebra por carteira: quanto de cada
 * carteira, o valor, a fatia e o preço médio de lá. Editar fica na carteira
 * (cada uma tem o seu livro): "Abrir em…" troca para ela. Acima da tabela, o
 * caminho para a página do ativo, que é uma só para todas as carteiras.
 */
export function HoldingsSheet({ asset, onClose }: Readonly<HoldingsSheetProps>) {
  const money = useMoney();
  const { select } = usePortfolioScope();
  const nameOf = usePortfolioName();
  const label = (h: AssetPortfolioPart) => nameOf(h.portfolio_id) ?? "Outra carteira";
  const holdings = asset?.portfolios ?? [];
  const total = asset?.current_value ?? 0;
  const spec = holdingsSortSpec(asset, label, total);
  const sort = useSort(spec, { count: holdings.length });
  // O preço ao vivo muda o valor e a fatia no lugar, sem mover a linha.
  const rows = useStableOrder(holdings, (h) => h.portfolio_id, spec, sort.state);

  const open = (holding: AssetPortfolioPart) => {
    onClose();
    select(holding.portfolio_id);
    navigate("carteira");
  };

  const columns: DataColumn<AssetPortfolioPart>[] = [
    { key: "portfolio", label: "Carteira", rowHeader: true, sortBy: "portfolio", cell: (h) => label(h) },
    { key: "quantity", label: "Quantidade", align: "end", sortBy: "quantity", cell: (h) => (asset ? quantityOf(asset, h, money) : "") },
    { key: "value", label: "Valor", align: "end", sortBy: "value", cell: (h) => money.brl(h.current_value) },
    { key: "share", label: "Fatia", align: "end", sortBy: "share", cell: (h) => formatPercent(holdingShare(h, total)) },
    {
      key: "average",
      label: "Preço médio",
      align: "end",
      sortBy: "average",
      cell: (h) => (h.average_price === null ? "—" : money.brl(h.average_price)),
    },
    {
      key: "open",
      label: "Abrir",
      align: "end",
      cell: (h) => (
        <button type="button" className="link-btn" onClick={() => open(h)} aria-label={`Abrir ${label(h)}`}>
          Abrir
        </button>
      ),
    },
  ];

  const count = holdings.length;
  return (
    <Sheet
      open={asset !== null}
      onClose={onClose}
      title={asset ? assetName(asset) : ""}
      description={asset ? `${money.brl(total)} em ${count} ${plural(count, ["carteira", "carteiras"])}` : undefined}
    >
      {asset && (
        <div className="holdings">
          <AssetPageLine asset={asset} tabs={false} />
          <DataTable
            caption={`${assetName(asset)} por carteira`}
            columns={columns}
            rows={rows}
            rowKey={(h) => h.portfolio_id}
            sorting={sort}
            cozy
            empty="O servidor não mandou a quebra por carteira."
          />
          <p className="field__hint holdings__hint">
            Em Todas a posição é a soma das carteiras. Para editar, lançar ou transferir, abra a carteira.
          </p>
        </div>
      )}
    </Sheet>
  );
}
