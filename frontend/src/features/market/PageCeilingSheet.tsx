import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { analysisKeys } from "../../api/analysis";
import { ceilingKeys } from "../../api/ceiling";
import { errorMessage } from "../../api/client";
import { priceReferencesKeys } from "../../api/priceReferences";
import type { MarketReferences } from "../../api/priceReferencesTypes";
import { useUpdateAsset } from "../../api/queries";
import { MagneticButton } from "../../components/MagneticButton";
import { Sheet } from "../../components/Sheet";
import { useToast } from "../../components/toastContext";
import { choiceOf, draftChanges, draftOf, type CeilingDraft } from "../../lib/ceilingText";
import { CeilingPicker } from "../ceiling/CeilingPicker";
import { pickerItem } from "./pickerItem";

type PageCeilingSheetProps = {
  refs: MarketReferences;
  open: boolean;
  onClose: () => void;
};

/**
 * "Mudar o teto" na Página do ativo: a mesma folha da Análise (`CeilingPicker`),
 * com Sem teto, cada método com o valor de hoje e Valor próprio. Só aparece
 * para o papel da carteira escolhida; confirmar grava e refaz a Análise e as
 * referências da página.
 */
export function PageCeilingSheet({ refs, open, onClose }: Readonly<PageCeilingSheetProps>) {
  const item = pickerItem(refs);
  const client = useQueryClient();
  const toast = useToast();
  const update = useUpdateAsset();
  const [draft, setDraft] = useState<CeilingDraft>(() => draftOf(refs.ceiling, refs.price ?? 0));
  const [openedFor, setOpenedFor] = useState(open);
  // Cada vez que abre, a escolha começa no teto gravado.
  if (open !== openedFor) {
    setOpenedFor(open);
    if (open) setDraft(draftOf(refs.ceiling, refs.price ?? 0));
  }
  if (!item) return null;

  const confirm = () => {
    if (!draftChanges(draft, refs.ceiling)) {
      onClose();
      return;
    }
    update.mutate(
      { id: item.asset_id, body: { ceiling: choiceOf(draft) } },
      {
        onSuccess: () => {
          void client.invalidateQueries({ queryKey: analysisKeys.all });
          void client.invalidateQueries({ queryKey: ceilingKeys.all });
          void client.invalidateQueries({ queryKey: priceReferencesKeys.all });
          // O teto trocado aqui deixa de ser o do assistente: o rastro "Escolhido via MCP" sai.
          void client.invalidateQueries({ queryKey: ["assistants"] });
          toast({ tone: "success", message: draft.kind === "none" ? `Teto de ${refs.symbol} removido.` : `Teto de ${refs.symbol} atualizado.` });
          onClose();
        },
        onError: (error) => toast({ tone: "error", message: errorMessage(error) }),
      },
    );
  };

  return (
    <Sheet
      open={open}
      onClose={onClose}
      title={`Teto de ${refs.symbol}`}
      description="O teto é seu: escolha um método, um valor próprio ou nenhum. Acima dele o ativo fica fora do aporte."
      footer={
        <>
          <MagneticButton variant="ghost" magnetic={false} onClick={onClose}>
            Cancelar
          </MagneticButton>
          <MagneticButton loading={update.isPending} disabled={draft.kind === "manual" && draft.value <= 0} onClick={confirm}>
            Confirmar
          </MagneticButton>
        </>
      }
    >
      <CeilingPicker
        name={refs.symbol}
        priceNow={refs.price}
        family={refs.family}
        item={item}
        market={refs.market}
        bazinYield={refs.bazin_yield}
        value={draft}
        onChange={setDraft}
        manualStart={refs.price ?? 0}
      />
    </Sheet>
  );
}
