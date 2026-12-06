import { errorMessage } from "../../api/client";
import { useStudyList, useStudyListAdd, useStudyListRemove } from "../../api/studyList";
import type { StudyClass } from "../../api/studyListTypes";
import { Panel } from "../../components/Layout";
import { StudyNotice } from "./StudyListPanel";
import { STUDY_CLASS_LABEL } from "./studyListStory";

type Props = Readonly<{ symbol: string; assetClass: StudyClass }>;

/** A frase do estado: na lista, cheia, ou o convite com o que a lista dá. */
function stateText(symbol: string, listed: boolean, full: boolean, count: string): string {
  if (listed) return `${symbol} está na sua lista de estudo (${count}): a régua e a renda por cota dele aparecem em Mercado › Seguidos.`;
  if (full) return `A lista de estudo está cheia (${count}). Tire um papel em Mercado › Seguidos para pôr ${symbol}.`;
  return `Na lista de estudo, ${symbol} ganha a régua (o que o dado público responde das suas perguntas) e a renda por cota sem estar na carteira. A lista tem ${count} papéis.`;
}

/**
 * O botão "Pôr na lista de estudo" da página de um papel dos EUA que não está
 * na carteira, com o aviso fixo e a contagem do limite.
 */
export function StudyListAction({ symbol, assetClass }: Props) {
  const list = useStudyList();
  const add = useStudyListAdd();
  const remove = useStudyListRemove();
  if (!list.data) return null;
  const listed = list.data.items.some((item) => item.symbol === symbol);
  const full = list.data.count >= list.data.limit;
  const error = add.error ?? remove.error;
  return (
    <Panel title="Lista de estudo" compact className="study-action">
      <p className="study-action__text">{stateText(symbol, listed, full, `${list.data.count} de ${list.data.limit}`)}</p>
      <StudyNotice />
      <div className="study-action__buttons">
        {listed ? (
          <>
            <a className="link-btn" href="#/mercado/seguidos">
              Ver em Seguidos
            </a>
            <button type="button" className="btn btn--ghost" disabled={remove.isPending} onClick={() => remove.mutate(symbol)}>
              Tirar da lista de estudo
            </button>
          </>
        ) : (
          <button type="button" className="btn btn--soft" disabled={full || add.isPending} onClick={() => add.mutate({ symbol, assetClass })}>
            Pôr na lista de estudo
          </button>
        )}
        {!listed && <span className="field__hint">como {STUDY_CLASS_LABEL[assetClass]}</span>}
      </div>
      {error && (
        <p className="form-error" role="alert">
          {errorMessage(error)}
        </p>
      )}
    </Panel>
  );
}
