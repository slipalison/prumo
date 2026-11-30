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
 * Em "Todas", tocar num ativo abre a quebra por carteira: quanto de cada
 * carteira, o valor, a fatia e o preço médio de lá. Editar fica na carteira
 * (cada uma tem o seu livro): "Abrir em…" troca para ela.
 */
export function HoldingsSheet({ asset, onClose }: Readonly<HoldingsSheetProps>) {
  const money = useMoney();
  const { select } = usePortfolioScope();
  const nameOf = usePortfolioName();
  const label = (h: AssetPortfolioPart) => nameOf(h.portfolio_id) ?? "Outra carteira";
  const holdings = asset?.portfolios ?? [];
  const total = asset?.current_value ?? 0;

  const open = (holding: AssetPortfolioPart) => {
    onClose();
    select(holding.portfolio_id);
    navigate("carteira");
  };

  const columns: DataColumn<AssetPortfolioPart>[] = [
    { key: "portfolio", label: "Carteira", rowHeader: true, cell: (h) => label(h) },
    { key: "quantity", label: "Quantidade", align: "end", cell: (h) => (asset ? quantityOf(asset, h, money) : "") },
    { key: "value", label: "Valor", align: "end", cell: (h) => money.brl(h.current_value) },
    { key: "share", label: "Fatia", align: "end", cell: (h) => formatPercent(holdingShare(h, total)) },
    {
      key: "average",
      label: "Preço médio",
      align: "end",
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
          <DataTable
            caption={`${assetName(asset)} por carteira`}
            columns={columns}
            rows={holdings}
            rowKey={(h) => h.portfolio_id}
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
