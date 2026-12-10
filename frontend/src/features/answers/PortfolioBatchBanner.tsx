import { useState } from "react";
import type { AnswersTarget, AssetAnswers } from "../../api/answersTypes";
import { BatchSlot } from "./StudyAnswers";
import { useAnswerFlow } from "./useAnswerFlow";

/*
 * O lote do assistente na aba Nota da folha do ativo (decisão do dono: o
 * assistente também responde quem está na carteira, e a tela destaca o que
 * mudou e oferece o Desfazer ali). As respostas do ativo vêm do mesmo
 * endpoint pelo símbolo, que traz a origem de cada uma e o lote mais novo.
 */

type BannerProps = {
  target: AnswersTarget;
  data: AssetAnswers | undefined;
  /** O rascunho das respostas difere do salvo: desfazer agora apagaria o que a pessoa mudou. */
  dirty: boolean;
};

export function PortfolioBatchBanner({ target, data, dirty }: Readonly<BannerProps>) {
  const flow = useAnswerFlow(target);
  const [seen] = useState(() => new Set<string>());
  if (!data?.latest_mcp_batch) return null;
  return (
    <>
      <BatchSlot data={data} flow={flow} seen={seen} blockedReason={dirty ? "Salve ou desfaça as respostas mudadas antes de desfazer as do assistente." : null} />
      <p className="sr-only" aria-live="polite">
        {flow.live}
      </p>
    </>
  );
}
