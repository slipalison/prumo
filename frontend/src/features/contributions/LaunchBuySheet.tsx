import { useId, useState } from "react";
import type { Asset, AssetClass, Portfolio } from "../../api/types";
import { ASSET_CLASSES } from "../../api/types";
import { Sheet } from "../../components/Sheet";
import { CLASS_META } from "../../lib/assetClasses";
import { assetName } from "../../lib/rating";
import { TransactionForm } from "../ledger/TransactionForm";
import { PortfolioChoices } from "../portfolios/AllScope";

type LaunchBuySheetProps = {
  open: boolean;
  onClose: () => void;
  /** A carteira de agora; `null` em "Todas" (a folha pede a carteira primeiro). */
  portfolio: Portfolio | null;
  /** O ativo já escolhido no filtro da página (o campo abre nele). */
  preferred?: string;
  /** Em "Todas", antes de trocar de carteira: guarda no endereço que a folha abre de novo lá. */
  onBeforeSelect: () => void;
};

/** Os ativos da carteira por classe, na ordem das classes do Prumo e por nome dentro delas. */
function groupsOf(assets: readonly Asset[]): Array<{ assetClass: AssetClass; assets: Asset[] }> {
  return ASSET_CLASSES.map((assetClass) => ({
    assetClass,
    assets: assets.filter((a) => a.asset_class === assetClass).sort((a, b) => assetName(a).localeCompare(assetName(b), "pt-BR", { numeric: true })),
  })).filter((g) => g.assets.length > 0);
}

/** "KNRI11 · Kinea Renda Imobiliária"; título do Tesouro e renda fixa sem ticker, pelo nome. */
function optionLabel(asset: Asset): string {
  const name = assetName(asset);
  return asset.symbol === name ? `${name} · ${asset.display_name}` : name;
}

function preferredAsset(assets: readonly Asset[], preferred: string | undefined): string {
  if (!preferred) return "";
  const upper = preferred.toUpperCase();
  return assets.find((a) => a.symbol?.toUpperCase() === upper || a.id === preferred)?.id ?? "";
}

/**
 * "Lançar compra" (decisão D6): escolher o ativo da carteira e abrir ali o
 * formulário do livro (o mesmo da folha do ativo, sem copiar a lógica). Em
 * "Todas", pergunta antes a carteira: a escrita vale para uma carteira só.
 * Depois de salvar, a página lê de novo (o livro invalida os aportes).
 */
export function LaunchBuySheet({ open, onClose, portfolio, preferred, onBeforeSelect }: Readonly<LaunchBuySheetProps>) {
  return (
    <Sheet open={open} onClose={onClose} title="Lançar compra" description={portfolio ? "Escolha o ativo e preencha a compra; ela entra no livro do ativo." : "Em qual carteira?"}>
      {open && portfolio && <AssetStep portfolio={portfolio} preferred={preferred} onDone={onClose} />}
      {open && !portfolio && (
        <div className="launch-buy__portfolio">
          <p className="field__hint">Em Todas você vê a soma das carteiras; a compra entra no livro de uma delas. Escolha a carteira:</p>
          <PortfolioChoices label={(name) => `Lançar compra em ${name}`} onBeforeSelect={onBeforeSelect} />
        </div>
      )}
    </Sheet>
  );
}

function AssetStep({ portfolio, preferred, onDone }: Readonly<{ portfolio: Portfolio; preferred?: string; onDone: () => void }>) {
  const fieldId = useId();
  const [assetId, setAssetId] = useState(() => preferredAsset(portfolio.assets, preferred));
  const asset = portfolio.assets.find((a) => a.id === assetId) ?? null;
  if (portfolio.assets.length === 0) {
    return (
      <p className="field__hint">
        Esta carteira ainda não tem ativo. Adicione o primeiro em <a href="#/carteira/posicoes">Carteira › Posições</a> e lance a compra aqui
        ou na folha dele.
      </p>
    );
  }
  return (
    <div className="launch-buy">
      <div className="field">
        <label htmlFor={fieldId} className="field__label">
          Ativo
        </label>
        <select id={fieldId} className="text-input" value={assetId} onChange={(event) => setAssetId(event.target.value)}>
          <option value="">Escolha o ativo</option>
          {groupsOf(portfolio.assets).map((group) => (
            <optgroup key={group.assetClass} label={CLASS_META[group.assetClass].label}>
              {group.assets.map((a) => (
                <option key={a.id} value={a.id}>
                  {optionLabel(a)}
                </option>
              ))}
            </optgroup>
          ))}
        </select>
        <p className="field__hint">Ativo novo? Adicione em Carteira › Posições; ele aparece aqui.</p>
      </div>
      {asset && <TransactionForm key={asset.id} asset={asset} onDone={onDone} />}
    </div>
  );
}
