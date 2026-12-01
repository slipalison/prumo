import { useState } from "react";
import { useAdoptAutoAnswers } from "../../api/autoAnswers";
import type { AdoptResult } from "../../api/autoAnswersTypes";
import { errorMessage } from "../../api/client";
import { MagneticButton } from "../../components/MagneticButton";
import { TermText } from "../../components/TermText";
import { useToast } from "../../components/toastContext";
import { formatScore, plural } from "../../lib/format";
import { adoptSummary, answerWord } from "./autoAnswersStory";
import "../../styles/autoAnswers.css";

type AdoptPreviewProps = {
  /** Só estes ativos; ausente = a carteira inteira. */
  assetIds?: string[];
  /** O texto do botão que abre a prévia. */
  label: string;
  /** Sem poder usar agora (rascunho por salvar, "Todas"): o motivo no lugar do botão. */
  blockedReason?: string | null;
  onApplied?: () => void;
};

const scoreText = (score: number, source: AdoptResult["assets"][number]["score_source_after"]) =>
  source === "none" ? "sem nota" : formatScore(score);

/**
 * "Usar o dado" em lote, com a prévia antes: quais respostas passam a ser do
 * dado, quais mudam de valor, como fica a nota (e que o aporte muda com ela).
 * Nada é gravado sem "Confirmar".
 */
export function AdoptPreview({ assetIds, label, blockedReason, onApplied }: Readonly<AdoptPreviewProps>) {
  const adopt = useAdoptAutoAnswers();
  const toast = useToast();
  const [preview, setPreview] = useState<AdoptResult | null>(null);
  const [seen] = useState(() => new Set<string>());

  const ask = () =>
    adopt.mutate(
      { apply: false, asset_ids: assetIds },
      { onSuccess: setPreview, onError: (error) => toast({ tone: "error", message: errorMessage(error) }) },
    );

  const confirm = () =>
    adopt.mutate(
      { apply: true, asset_ids: assetIds },
      {
        onSuccess: (result) => {
          setPreview(null);
          toast({
            tone: "success",
            message: `${result.handed_over} ${plural(result.handed_over, ["resposta passou", "respostas passaram"])} a acompanhar o dado.`,
          });
          onApplied?.();
        },
        onError: (error) => toast({ tone: "error", message: errorMessage(error) }),
      },
    );

  if (!preview) {
    if (blockedReason) return <p className="field__hint">{blockedReason}</p>;
    return (
      <div>
        <MagneticButton variant="soft" magnetic={false} loading={adopt.isPending} onClick={ask}>
          {label}
        </MagneticButton>
      </div>
    );
  }

  return (
    <section className="adopt" aria-label="O que muda ao usar o dado">
      <p className="adopt__summary" role="status">
        {adoptSummary(preview)}
      </p>
      {preview.assets.length > 0 && (
        <ul className="adopt__assets">
          {preview.assets.map((asset) => (
            <li key={asset.asset_id} className="adopt__asset">
              <p className="adopt__asset-head">
                <strong>{asset.label}</strong>: nota {scoreText(asset.score_before, asset.score_source_before)} →{" "}
                {scoreText(asset.score_after, asset.score_source_after)}
              </p>
              <ul className="adopt__changes">
                {asset.handovers.map((h) => (
                  <li key={h.question_id}>
                    <TermText seen={seen}>{h.prompt}</TermText>{" "}
                    <span className="adopt__move">
                      {h.from === h.to ? `${answerWord(h.from)} (igual ao dado)` : `${answerWord(h.from)} → ${answerWord(h.to)}`}
                    </span>
                  </li>
                ))}
              </ul>
            </li>
          ))}
        </ul>
      )}
      <p className="field__hint">Depois disso, essas respostas mudam sozinhas quando o dado mudar. Responder à mão por cima volta a ser seu.</p>
      <div className="adopt__actions">
        {preview.handed_over > 0 && (
          <MagneticButton magnetic={false} loading={adopt.isPending} onClick={confirm}>
            Confirmar
          </MagneticButton>
        )}
        <MagneticButton variant="ghost" magnetic={false} onClick={() => setPreview(null)}>
          {preview.handed_over > 0 ? "Cancelar" : "Fechar"}
        </MagneticButton>
      </div>
    </section>
  );
}
