import { useId, useState } from "react";
import { errorMessage } from "../../api/client";
import { useUpdateAsset } from "../../api/queries";
import { useQuestionnairePreview } from "../../api/questionnaire";
import type { Asset, QuestionnaireKind, QuestionnaireSide } from "../../api/types";
import { MagneticButton } from "../../components/MagneticButton";
import { Term } from "../../components/Term";
import { useToast } from "../../components/toastContext";
import { formatPercent, formatScore } from "../../lib/format";
import { assetName } from "../../lib/rating";
import { QUESTIONNAIRE_HINT, QUESTIONNAIRE_LABEL, VENUE_LABEL, isEtfKind, questionnaireOf, whyText } from "./etfQuestionnaire";
import "../../styles/etf.css";

type HeaderProps = {
  asset: Asset;
  /** Há resposta mudada por salvar: trocar de tipo espera (a troca grava na hora). */
  dirty: boolean;
};

function sideScore(side: QuestionnaireSide): string {
  return side.score_source === "none" ? "Sem nota" : `Nota ${formatScore(side.score)}`;
}

function sideWeight(side: QuestionnaireSide): string {
  if (side.weight === 0) return "fora do aporte";
  const share = side.class_share === null ? "" : `, ${formatPercent(side.class_share * 100)} da classe`;
  return `peso ${side.weight}${share}`;
}

/** "Ver como fica": antes e depois, lado a lado, com nota, peso e quantas respostas. */
function PreviewCompare({ assetId, kind }: Readonly<{ assetId: string; kind: QuestionnaireKind }>) {
  const preview = useQuestionnairePreview(assetId, kind);
  if (preview.isPending) return <p className="field__hint">Calculando como fica…</p>;
  if (preview.isError) return <p className="form-error">{errorMessage(preview.error)}</p>;
  const { from, to, manual } = preview.data;
  const rows: Array<{ label: string; side: QuestionnaireSide }> = [
    { label: "Hoje", side: from },
    { label: "Depois", side: to },
  ];
  // `<output>` (papel `status`) só aceita conteúdo de frase: os blocos são `span` com `display: block`.
  return (
    <output className="etf-preview">
      <span className="etf-preview__grid">
        {rows.map(({ label, side }) => (
          <span key={label} className="etf-preview__side">
            <span className="etf-preview__label">
              {label}: {side.kind ? QUESTIONNAIRE_LABEL[side.kind] : "sem questionário"}
            </span>
            <span className="etf-preview__value">
              <strong>{sideScore(side)}</strong> · {sideWeight(side)}
            </span>
            <span className="etf-preview__value field__hint">
              {side.answered} de {side.questions} perguntas com resposta (sua ou do dado)
            </span>
          </span>
        ))}
      </span>
      {manual && (
        <span className="etf-preview__note field__hint">A nota na mão vence o questionário: a troca não muda a nota de hoje.</span>
      )}
      <span className="etf-preview__note field__hint">
        As respostas de agora ficam guardadas: voltar ao tipo de antes traz a nota de antes.
      </span>
    </output>
  );
}

/**
 * O tipo do questionário e por que (o "Escolhido porque"), o "Trocar tipo"
 * com a prévia, e o aviso do ETF que ficou no de empresas (a migração
 * congelada): nada muda sem a pessoa confirmar.
 */
export function QuestionnaireHeader({ asset, dirty }: Readonly<HeaderProps>) {
  const q = questionnaireOf(asset);
  const [choosing, setChoosing] = useState(false);
  const [picked, setPicked] = useState<QuestionnaireKind | null>(null);
  const [previewing, setPreviewing] = useState(false);
  const update = useUpdateAsset();
  const toast = useToast();
  const group = useId();
  const name = assetName(asset);
  const suggested = q.etf?.suggested ?? null;

  if (q.options.length < 2 && !q.etf) return null;

  const commit = (kind: QuestionnaireKind | null, message: string) =>
    update.mutate(
      { id: asset.id, body: { questionnaire: kind } },
      {
        onSuccess: () => {
          toast({ tone: "success", message });
          setChoosing(false);
          setPreviewing(false);
          setPicked(null);
        },
        onError: (error) => toast({ tone: "error", message: errorMessage(error) }),
      },
    );

  return (
    <section className="etf-type" aria-label="Tipo do questionário">
      <div className="etf-type__head">
        <p className="etf-type__why">
          <span className="etf-type__label">Tipo</span> {whyText(q)}
          {q.etf && isEtfKind(q.kind) && <span className="etf-type__venue"> {VENUE_LABEL[q.venue]}.</span>}
        </p>
        {!choosing && (
          <button type="button" className="link-btn" onClick={() => setChoosing(true)} disabled={dirty}>
            Trocar tipo
          </button>
        )}
      </div>
      {dirty && !choosing && <p className="field__hint">Salve ou desfaça as respostas mudadas antes de trocar o tipo.</p>}

      {q.offer && !choosing && suggested && (
        <div className="etf-offer" role="note">
          <p className="etf-offer__text">
            {name} é um <Term id="etf">ETF</Term> e tem um questionário próprio ({QUESTIONNAIRE_LABEL[suggested]}). Ele segue no de
            empresas porque você já respondeu lá; a nota só muda se você confirmar.
          </p>
          {previewing && <PreviewCompare assetId={asset.id} kind={suggested} />}
          <div className="etf-offer__actions">
            {previewing ? (
              <MagneticButton
                magnetic={false}
                loading={update.isPending}
                onClick={() => commit(suggested, `${name} agora usa o questionário de ETF.`)}
              >
                Confirmar a troca
              </MagneticButton>
            ) : (
              <MagneticButton variant="soft" magnetic={false} onClick={() => setPreviewing(true)}>
                Ver como fica
              </MagneticButton>
            )}
            <MagneticButton
              variant="ghost"
              magnetic={false}
              loading={update.isPending}
              onClick={() => commit("stocks", `${name} fica no questionário de empresas.`)}
            >
              Manter o de empresas
            </MagneticButton>
          </div>
        </div>
      )}

      {choosing && (
        <fieldset className="etf-choose">
          <legend className="etf-choose__legend">Qual questionário {name} responde?</legend>
          {q.options.map((kind) => (
            <label key={kind} className="etf-choose__option">
              <input
                type="radio"
                name={group}
                value={kind}
                checked={(picked ?? q.kind) === kind}
                onChange={() => setPicked(kind)}
              />
              <span>
                <strong>{QUESTIONNAIRE_LABEL[kind]}</strong>
                {kind === suggested && <span className="etf-choose__tag">o que o Prumo reconhece</span>}
                <span className="field__hint etf-choose__hint">{QUESTIONNAIRE_HINT[kind]}</span>
              </span>
            </label>
          ))}
          {picked && picked !== q.kind && <PreviewCompare assetId={asset.id} kind={picked} />}
          <div className="etf-offer__actions">
            <MagneticButton
              magnetic={false}
              loading={update.isPending}
              disabled={!picked || picked === q.kind}
              onClick={() => picked && commit(picked, `${name} agora usa o questionário ${QUESTIONNAIRE_LABEL[picked]}.`)}
            >
              Confirmar a troca
            </MagneticButton>
            {q.chosen && (
              <MagneticButton
                variant="soft"
                magnetic={false}
                loading={update.isPending}
                onClick={() => commit(null, `${name} voltou ao questionário que o Prumo reconhece.`)}
              >
                Voltar ao do Prumo
              </MagneticButton>
            )}
            <MagneticButton
              variant="ghost"
              magnetic={false}
              onClick={() => {
                setChoosing(false);
                setPicked(null);
              }}
            >
              Cancelar
            </MagneticButton>
          </div>
        </fieldset>
      )}
    </section>
  );
}
