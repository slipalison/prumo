import { AnimatePresence, motion } from "motion/react";
import { useEffect, useId, useRef, useState, type SubmitEvent, type KeyboardEvent } from "react";
import { errorMessage } from "../../api/client";
import { useAutoRules, useSetQuestionRule } from "../../api/autoAnswers";
import type { AutoRule } from "../../api/autoAnswersTypes";
import { useAddQuestion, useDeleteQuestion, useResetChecklist, useUpdateQuestion } from "../../api/queries";
import type { ChecklistKind, ChecklistQuestion, ClassChecklistKind, Portfolio } from "../../api/types";
import { IconEdit, IconPlus, IconTrash } from "../../components/icons";
import { Grid, Page, PageHeader, Panel } from "../../components/Layout";
import { MagneticButton } from "../../components/MagneticButton";
import { Term } from "../../components/Term";
import { TermText } from "../../components/TermText";
import { useToast } from "../../components/toastContext";
import { CHECKLIST_CLASSES, CLASS_META } from "../../lib/assetClasses";
import { plural } from "../../lib/format";
import { AdoptPreview } from "../autoAnswers/AdoptPreview";
import { divergences, divergenceTitle } from "../autoAnswers/autoAnswersStory";
import { CHECKLIST_PART_LABEL, CHECKLIST_PART_SCOPE, ETF_CHECKLISTS, questionnaireOf } from "../etf/etfQuestionnaire";
import "../../styles/autoAnswers.css";
import "../../styles/etf.css";

type CriteriaScreenProps = { portfolio: Portfolio };

const KINDS: ClassChecklistKind[] = ["stocks", "real_estate"];

const lowerFirst = (text: string) => text.charAt(0).toLowerCase() + text.slice(1);

/** Quantos ativos da carteira respondem este checklist (pelo questionário de cada um). */
function usageOf(portfolio: Portfolio, kind: ChecklistKind): number {
  return portfolio.assets.filter((a) => questionnaireOf(a).checklists.includes(kind)).length;
}

export function CriteriaScreen({ portfolio }: Readonly<CriteriaScreenProps>) {
  const rules = useAutoRules();
  return (
    <Page className="criteria">
      <PageHeader
        title="As perguntas que dão a nota"
        summary={
          <>
            As perguntas do <Term id="checklist">checklist</Term> de cada tipo de ativo. As respostas viram a{" "}
            <Term id="nota">nota</Term> que reparte o aporte.
          </>
        }
        infoLabel="Como a nota é calculada"
        info={
          <>
            Cada <strong className="yes">sim</strong> soma 1, cada <strong className="no">não</strong> tira 1, e o que ficou sem
            resposta não conta: a nota pode ficar negativa. No aporte, nota 0 ou mais pesa nota + 1 (0 ainda recebe); nota
            negativa fica fora. Ativo sem nenhuma resposta fica sem nota, também fora.
          </>
        }
      />
      <Grid cols={2} alignStart>
        {KINDS.map((kind) => (
          <ChecklistCard
            key={kind}
            kind={kind}
            questions={portfolio.checklists[kind]}
            usage={usageOf(portfolio, kind)}
            rules={rules.data?.[kind] ?? []}
          />
        ))}
      </Grid>
      {/* O questionário de ETF: o núcleo, um bloco por tipo e o complemento de fora, todos abertos. */}
      <section className="criteria__group" aria-labelledby="criteria-etf">
        <h2 id="criteria-etf" className="section-title criteria__group-title">
          Fundos de índice (ETF)
        </h2>
        <p className="field__hint criteria__group-hint">
          Todo <Term id="etf">ETF</Term> responde o núcleo e o bloco do tipo dele; o de exposição de fora soma o complemento internacional. O tipo de
          cada ETF aparece na aba Nota, onde dá para trocar.
        </p>
        <Grid cols={2} alignStart>
          {ETF_CHECKLISTS.map((kind) => (
            <ChecklistCard
              key={kind}
              kind={kind}
              questions={portfolio.checklists[kind] ?? []}
              usage={usageOf(portfolio, kind)}
              rules={rules.data?.[kind] ?? []}
            />
          ))}
        </Grid>
      </section>
      <FollowDataPanel portfolio={portfolio} />
    </Page>
  );
}

/**
 * "Acompanhar o dado" na carteira inteira: as respostas da pessoa nas
 * perguntas que o dado responde passam a ser as dele (com a prévia e a
 * confirmação), e mudam sozinhas quando o dado mudar.
 */
function FollowDataPanel({ portfolio }: Readonly<{ portfolio: Portfolio }>) {
  const all = portfolio.scope === "all";
  const counts = divergences(portfolio.assets);
  return (
    <Panel
      className="follow-data"
      title={divergenceTitle(counts)}
      subtitle="Respostas suas nas perguntas que o Prumo responde pelo dado público, nesta carteira"
      info="A pergunta ligada a uma regra responde sozinha onde você não respondeu. Usar o dado apaga as suas respostas nessas perguntas: a automática passa a valer e a mudar sozinha quando o dado mudar. Responder à mão por cima volta a ser sua."
      infoLabel="Como funciona o acompanhar o dado"
    >
      <AdoptPreview
        label="Usar o dado na carteira toda"
        blockedReason={all ? "Escolha uma carteira para usar o dado em lote." : null}
      />
    </Panel>
  );
}

type ChecklistCardProps = { kind: ChecklistKind; questions: ChecklistQuestion[]; usage: number; rules: AutoRule[] };

function ChecklistCard({ kind, questions, usage, rules }: Readonly<ChecklistCardProps>) {
  const inputId = useId();
  const [draft, setDraft] = useState("");
  const [confirmReset, setConfirmReset] = useState(false);
  const add = useAddQuestion();
  const reset = useResetChecklist();
  const toast = useToast();
  const label = CHECKLIST_PART_LABEL[kind];
  const scope =
    kind === "stocks" || kind === "real_estate"
      ? `vale para ${CHECKLIST_CLASSES[kind].map((c) => CLASS_META[c].label).join(" e ")}`
      : lowerFirst((CHECKLIST_PART_SCOPE[kind] ?? "").replace(/\.$/, ""));
  // As siglas das perguntas (ROE, P/VP…) levam a explicação uma vez neste checklist (um bloco).
  const [seen] = useState(() => new Set<string>());

  const submit = (event: SubmitEvent) => {
    event.preventDefault();
    const prompt = draft.trim();
    if (!prompt) return;
    add.mutate(
      { checklist: kind, prompt },
      {
        onSuccess: () => setDraft(""),
        onError: (error) => toast({ tone: "error", message: errorMessage(error) }),
      },
    );
  };

  const restore = () => {
    reset.mutate(kind, {
      onSuccess: () => {
        setConfirmReset(false);
        toast({ tone: "info", message: `Perguntas de ${label} voltaram ao padrão.` });
      },
      onError: (error) => toast({ tone: "error", message: errorMessage(error) }),
    });
  };

  return (
    <Panel
      className="checklist"
      title={label}
      subtitle={`${questions.length} ${plural(questions.length, ["pergunta", "perguntas"])} · ${scope} · ${usage} ${plural(usage, ["ativo usa", "ativos usam"])}`}
    >

      <ol className="checklist__list">
        <AnimatePresence initial={false}>
          {questions.map((question, index) => (
            <motion.li
              key={question.id}
              layout
              initial={{ opacity: 0, height: 0 }}
              animate={{ opacity: 1, height: "auto" }}
              exit={{ opacity: 0, height: 0 }}
              className="checklist__item"
            >
              <QuestionRow question={question} number={index + 1} seen={seen} rules={rules} />
            </motion.li>
          ))}
        </AnimatePresence>
      </ol>
      {questions.length === 0 && (
        <p className="field__hint">Sem perguntas: os ativos daqui ficam sem nota (fora do aporte), a não ser que você dê a nota na mão.</p>
      )}

      <form className="checklist__add" onSubmit={submit}>
        <label htmlFor={inputId} className="sr-only">
          Nova pergunta para {label}
        </label>
        <input
          id={inputId}
          className="text-input"
          type="text"
          placeholder="Nova pergunta de sim ou não…"
          value={draft}
          onChange={(event) => setDraft(event.target.value)}
        />
        <MagneticButton type="submit" variant="soft" magnetic={false} disabled={!draft.trim()} loading={add.isPending} aria-label="Adicionar pergunta">
          <IconPlus />
        </MagneticButton>
      </form>

      <div className="checklist__reset">
        {confirmReset ? (
          <fieldset className="danger-zone__confirm" aria-label="Confirmar restauração">
            <span>Trocar pelas perguntas padrão? As respostas atuais somem.</span>
            <MagneticButton variant="danger" magnetic={false} loading={reset.isPending} onClick={restore}>
              Restaurar
            </MagneticButton>
            <MagneticButton variant="ghost" magnetic={false} onClick={() => setConfirmReset(false)}>
              Cancelar
            </MagneticButton>
          </fieldset>
        ) : (
          <button type="button" className="link-btn" onClick={() => setConfirmReset(true)}>
            Restaurar padrão
          </button>
        )}
      </div>
    </Panel>
  );
}

/**
 * "Responde sozinha: <regra>" ou "Só você responde", à vista; "Trocar" abre a
 * escolha no lugar (as regras deste checklist ou só você), um ajuste em linha.
 */
function RuleLine({ question, number, rules }: Readonly<{ question: ChecklistQuestion; number: number; rules: AutoRule[] }>) {
  const selectId = useId();
  const [choosing, setChoosing] = useState(false);
  const setRule = useSetQuestionRule();
  const toast = useToast();
  const current = rules.find((r) => r.code === question.auto_rule);
  const text = question.auto_rule === null ? "Só você responde" : `Responde sozinha: ${current?.label ?? question.auto_rule}`;
  const choose = (code: string) =>
    setRule.mutate(
      { id: question.id, rule: code === "" ? null : code },
      {
        onSuccess: () => setChoosing(false),
        onError: (error) => toast({ tone: "error", message: errorMessage(error) }),
      },
    );
  return (
    <div className="question__rule">
      {choosing ? (
        <>
          <label htmlFor={selectId} className="sr-only">
            Quem responde a pergunta {number}
          </label>
          <select
            id={selectId}
            value={question.auto_rule ?? ""}
            disabled={setRule.isPending}
            onChange={(event) => choose(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Escape") {
                event.stopPropagation();
                setChoosing(false);
              }
            }}
          >
            <option value="">Só você responde</option>
            {rules.map((rule) => (
              <option key={rule.code} value={rule.code}>
                {rule.label}
              </option>
            ))}
          </select>
          <button type="button" className="link-btn question__rule-btn" onClick={() => setChoosing(false)}>
            Fechar
          </button>
        </>
      ) : (
        <>
          <span>{text}</span>
          {rules.length > 0 && (
            <button
              type="button"
              className="link-btn question__rule-btn"
              aria-label={`Trocar quem responde a pergunta ${number}`}
              onClick={() => setChoosing(true)}
            >
              Trocar
            </button>
          )}
        </>
      )}
    </div>
  );
}

function QuestionRow({
  question,
  number,
  seen,
  rules,
}: Readonly<{ question: ChecklistQuestion; number: number; seen: Set<string>; rules: AutoRule[] }>) {
  const inputId = useId();
  const [editing, setEditing] = useState(false);
  const [text, setText] = useState(question.prompt);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const update = useUpdateQuestion();
  const remove = useDeleteQuestion();
  const toast = useToast();
  const editRef = useRef<HTMLInputElement>(null);

  // Foco na própria edição: a pessoa acabou de pedir para editar esta linha.
  useEffect(() => {
    if (editing) editRef.current?.focus();
  }, [editing]);

  const save = () => {
    const prompt = text.trim();
    if (!prompt || prompt === question.prompt) {
      setEditing(false);
      setText(question.prompt);
      return;
    }
    update.mutate(
      { id: question.id, prompt },
      {
        onSuccess: () => setEditing(false),
        onError: (error) => toast({ tone: "error", message: errorMessage(error) }),
      },
    );
  };

  const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key === "Enter") {
      event.preventDefault();
      save();
    } else if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      setEditing(false);
      setText(question.prompt);
    }
  };

  if (editing) {
    return (
      <div className="question question--editing">
        <span className="question__number">{number}</span>
        <label htmlFor={inputId} className="sr-only">
          Editar pergunta {number}
        </label>
        <input
          id={inputId}
          className="text-input"
          type="text"
          value={text}
          ref={editRef}
          onChange={(event) => setText(event.target.value)}
          onKeyDown={onKeyDown}
        />
        <MagneticButton variant="soft" magnetic={false} loading={update.isPending} onClick={save}>
          Salvar
        </MagneticButton>
      </div>
    );
  }

  return (
    <div className="question">
      <span className="question__number">{number}</span>
      <div>
        <p className="question__prompt">
          <TermText seen={seen}>{question.prompt}</TermText>
        </p>
        <RuleLine question={question} number={number} rules={rules} />
      </div>
      {confirmDelete ? (
        <fieldset className="question__confirm" aria-label="Confirmar remoção">
          <MagneticButton variant="danger" magnetic={false} loading={remove.isPending} onClick={() => remove.mutate(question.id)}>
            Remover
          </MagneticButton>
          <MagneticButton variant="ghost" magnetic={false} onClick={() => setConfirmDelete(false)}>
            Manter
          </MagneticButton>
        </fieldset>
      ) : (
        <div className="question__actions">
          <button type="button" className="icon-btn" aria-label={`Editar pergunta ${number}`} onClick={() => setEditing(true)}>
            <IconEdit />
          </button>
          <button
            type="button"
            className="icon-btn icon-btn--danger"
            aria-label={`Remover pergunta ${number}`}
            onClick={() => setConfirmDelete(true)}
          >
            <IconTrash />
          </button>
        </div>
      )}
    </div>
  );
}
