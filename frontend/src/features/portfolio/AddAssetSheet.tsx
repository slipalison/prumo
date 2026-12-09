import type { Asset, AssetClass } from "../../api/types";
import { Sheet } from "../../components/Sheet";
import { useToast } from "../../components/toastContext";
import { assetName } from "../../lib/rating";
import { broughtText } from "../answers/answersStory";
import { AssetForm } from "./AssetForm";

type AddAssetSheetProps = {
  open: boolean;
  initialClass?: AssetClass;
  /** O ticker já escrito (a página de um ativo do mercado abre o cadastro com ele). */
  initialSymbol?: string;
  onClose: () => void;
  onCreated: (asset: Asset) => void;
};

export function AddAssetSheet({ open, initialClass, initialSymbol, onClose, onCreated }: Readonly<AddAssetSheetProps>) {
  const toast = useToast();
  return (
    <Sheet open={open} onClose={onClose} title="Novo ativo" description="Digite o ticker. Pode ser um ativo que você ainda não comprou: com a nota, ele já entra no aporte.">
      <AssetForm
        key={`${initialClass ?? "any"}-${initialSymbol ?? ""}`}
        initialClass={initialClass}
        initialSymbol={initialSymbol}
        onCreated={(asset) => {
          const copied = asset.answers_copied ?? 0;
          toast({ tone: "success", message: copied > 0 ? broughtText(assetName(asset), copied) : `${assetName(asset)} entrou na carteira.` });
          onCreated(asset);
        }}
      />
    </Sheet>
  );
}
