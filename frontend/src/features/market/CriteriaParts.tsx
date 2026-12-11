import { useRef, type ReactNode } from "react";
import { errorMessage } from "../../api/client";
import { useAssetCriteria } from "../../api/basket";
import type { AssetCriteria, CriteriaCounts, CriteriaItem, CriteriaMarket, RowCriteria } from "../../api/basketTypes";
import type { AssetClass } from "../../api/types";
import { IconAlert, IconInfo } from "../../components/icons";
import { MagneticButton } from "../../components/MagneticButton";
import { Sheet } from "../../components/Sheet";
import { Skeleton } from "../../components/Skeleton";
import { SortBar } from "../../components/SortBar";
import "./criteriaScale.css";
import { useMoney } from "../../lib/privacy";
import { orderKey } from "../../lib/sort";
import { useReorderGlide } from "../../lib/useReorderGlide";
import { useSort, useStableOrder } from "../../lib/useSort";
import { answerWord, evidenceDetail } from "../autoAnswers/autoAnswersStory";
import { CRITERIA_SORT } from "./criteriaSort";
import {
  adherenceText,
  answeredOf,
  blankEvidenceText,
  countsParts,
  criteriaHeadline,
  insideLine,
  outEvidenceText,
  outsideNotice,
  portfolioBadge,
  rangeFooter,
  readingText,
  studyHref,
  tickKind,
} from "./criteriaStory";

/*
 * As peças da régua da pessoa ("Seus critérios", telas-f2-h §§ 0, 3 e 4),
 * iguais em toda tela: a célula, o aviso fixo de quem está fora, a régua em
 * traços, a lista "De onde vem" e a folha que a abre. Nada aqui tem cor de
 * juízo: Sim, Não e sem dado se distinguem pela palavra e pelo desenho do
 * traço, nunca por verde e vermelho.
 */

/**
 * A régua em traços: um por regra na régua, cheio no Sim, vazado no Não e
 * pontilhado no sem dado; as fora da régua não aparecem (não contam). Só
 * desenho: o texto ao lado diz a contagem.
 */
export function RulerTicks({ counts }: Readonly<{ counts: CriteriaCounts }>) {
  // Cada traço tem nome próprio (`yes-0`, `no-1`): a régua não reordena.
  const ticks = (
    [
      ["yes", counts.yes],
      ["no", counts.no],
      ["none", counts.no_data],
    ] as const
  ).flatMap(([kind, count]) => Array.from({ length: count }, (_, n) => ({ kind, id: `${kind}-${n}` })));
  if (ticks.length === 0) return null;
  return (
    <span className="ruler" aria-hidden="true">
      {ticks.map((tick, order) => (
        <span key={tick.id} className={`ruler__tick ruler__tick--${tick.kind}`} style={{ ["--tick" as string]: order }} />
      ))}
    </span>
  );
}

/** "5 sim · 1 não · 1 sem dado", quebrando só entre as partes (o "·" fica no fim da linha). */
function CountParts({ counts }: Readonly<{ counts: CriteriaCounts }>) {
  const parts = countsParts(counts);
  return (
    <>
      {parts.map((part, i) => (
        <span key={part} className="criteria-cell__part">
          {i < parts.length - 1 ? `${part} ·` : part}
        </span>
      ))}
    </>
  );
}

type CellProps = {
  criteria: RowCriteria;
  /** Abre a folha "De onde vem"; sem ele, a célula é só texto. */
  onOpen?: () => void;
  /** O nome do papel, para o rótulo do botão no leitor de tela. */
  symbol: string;
};

/**
 * A célula da régua: "5 sim · 1 não · 1 sem dado" e, embaixo, "84,6% da
 * régua · 6 de 7 respondidas"; na carteira, o selo com a nota completa.
 * Tocar abre "De onde vem".
 */
export function CriteriaCell({ criteria, onOpen, symbol }: Readonly<CellProps>) {
  const { rules } = answeredOf(criteria);
  const body = (
    <>
      <span className="criteria-cell__counts">{rules === 0 ? "—" : <CountParts counts={criteria} />}</span>
      <span className="criteria-cell__adherence">{adherenceText(criteria)}</span>
      {criteria.in_portfolio && <span className="criteria-cell__badge">{portfolioBadge(criteria.full_score)}</span>}
    </>
  );
  if (!onOpen || rules === 0) return <span className="criteria-cell">{body}</span>;
  return (
    <button type="button" className="criteria-cell criteria-cell--button" onClick={onOpen} aria-label={`${symbol}: de onde vem a régua dos seus critérios`}>
      {body}
    </button>
  );
}

type NoticeProps = {
  answered: number;
  questions: number;
  /** Os botões que vão junto ("Estudar", "Adicionar à carteira"). */
  children?: ReactNode;
  className?: string;
};

/** O aviso fixo de quem está fora da carteira (§ 1.4, texto exato), com as ações ao lado. */
export function OutsideNotice({ answered, questions, children, className }: Readonly<NoticeProps>) {
  return (
    <div className={className ? `outside-notice ${className}` : "outside-notice"}>
      <IconInfo className="outside-notice__icon" width={16} height={16} aria-hidden="true" />
      <p className="outside-notice__text">{outsideNotice(answered, questions)}</p>
      {children && <div className="outside-notice__actions">{children}</div>}
    </div>
  );
}

type ItemProps = Readonly<{ item: CriteriaItem; market: CriteriaMarket }>;

function ItemLine({ item, market }: ItemProps) {
  const money = useMoney();
  if (item.answer === null) {
    return <p className="criteria-item__evidence criteria-item__evidence--blank">{blankEvidenceText(item.evidence, market)}</p>;
  }
  return <p className="criteria-item__evidence">{evidenceDetail(item.evidence, money)}</p>;
}

/** Uma pergunta da pessoa e o que o dado público responde. */
function Item({ item, market }: ItemProps) {
  const kind = tickKind(item.answer);
  return (
    <li data-key={item.question_id} className={`criteria-item criteria-item--${kind}`}>
      <span className="criteria-item__answer">
        <span className={`ruler__tick ruler__tick--${kind}`} aria-hidden="true" />
        {item.answer === null ? "Sem dado" : `Pelo dado: ${answerWord(item.answer)}`}
      </span>
      <span className="criteria-item__prompt">{item.prompt}</span>
      <ItemLine item={item} market={market} />
    </li>
  );
}

/** Fora da régua: a regra não se aplica ao papel (não conta), com o motivo. */
function OutItem({ item, market }: ItemProps) {
  return (
    <li className="criteria-item criteria-item--out">
      <span className="criteria-item__prompt">{item.prompt}</span>
      <p className="criteria-item__evidence">{outEvidenceText(item.evidence, market)}</p>
    </li>
  );
}

/**
 * A lista "De onde vem", na ordem do questionário (ou na que a pessoa
 * escolher): cada pergunta ligada da pessoa com a resposta e a evidência
 * (número, período e fonte) e, no fim, as que ficam fora da régua deste
 * ativo, que não entram na ordem.
 */
export function CriteriaEvidence({ data }: Readonly<{ data: AssetCriteria }>) {
  const inScale = data.items.filter((i) => i.in_scale);
  const outside = data.items.filter((i) => !i.in_scale);
  const sort = useSort(CRITERIA_SORT, { count: inScale.length });
  const inside = useStableOrder(inScale, (item) => item.question_id, CRITERIA_SORT, sort.state);
  const list = useRef<HTMLOListElement>(null);
  useReorderGlide(list, sort.enabled ? CRITERIA_SORT.id : "", `${orderKey(sort.state)}#${inside.map((item) => item.question_id).join(",")}`);
  const reading = readingText(data.reading);
  return (
    <div className="criteria-evidence">
      {reading && (
        <p className="criteria-evidence__reading">
          <IconAlert width={14} height={14} aria-hidden="true" /> {reading}
        </p>
      )}
      {inside.length > 0 && (
        <div className="criteria-evidence__inside">
          <SortBar sort={sort} />
          <ol ref={list} className="criteria-items" aria-label="As suas perguntas ligadas e o que o dado público responde">
            {inside.map((item) => (
              <Item key={item.question_id} item={item} market={data.market} />
            ))}
          </ol>
        </div>
      )}
      {outside.length > 0 && (
        <section className="criteria-evidence__out" aria-label="Fora da régua deste ativo">
          <h4 className="criteria-evidence__out-title">Fora da régua deste ativo (não contam)</h4>
          <ul className="criteria-items">
            {outside.map((item) => (
              <OutItem key={item.question_id} item={item} market={data.market} />
            ))}
          </ul>
        </section>
      )}
      {data.full_score_range && <p className="criteria-evidence__footer">{rangeFooter(data.full_score_range, data.unanswered)}</p>}
    </div>
  );
}

/** O topo da folha e da seção: a régua em traços e a frase com a contagem. */
export function CriteriaSummary({ data }: Readonly<{ data: AssetCriteria }>) {
  return (
    <div className="criteria-summary">
      <RulerTicks counts={data} />
      <p className="criteria-summary__line">{adherenceText(data)}</p>
    </div>
  );
}

/** De quem abrir a folha; a classe, nos EUA, escolhe entre a régua de ação e a de REIT. */
export type CriteriaTarget = { symbol: string; market: CriteriaMarket; assetClass?: AssetClass };

type SheetProps = {
  target: CriteriaTarget | null;
  onClose: () => void;
  /** Adicionar à carteira (o cadastro de sempre); sem ele, o botão não aparece. */
  onAdd?: (symbol: string) => void;
};

function SheetBody({ data }: Readonly<{ data: AssetCriteria }>) {
  const { answered } = answeredOf(data);
  return (
    <>
      <p className="criteria-sheet__headline">{criteriaHeadline(data, data.scale)}</p>
      <CriteriaSummary data={data} />
      {data.in_portfolio ? (
        <p className="criteria-sheet__inside">
          {insideLine(data.full_score)}{" "}
          {data.asset_id && (
            <a className="link-btn" href={`#/carteira?ativo=${encodeURIComponent(data.symbol)}&aba=nota`}>
              Abrir na aba Nota
            </a>
          )}
        </p>
      ) : (
        <OutsideNotice answered={answered} questions={data.questions} />
      )}
      <CriteriaEvidence data={data} />
    </>
  );
}

/**
 * A folha "De onde vem" (`Sheet`), a mesma no Rastreador, na cesta e em "Para
 * estudar": o que o dado público responde de cada pergunta ligada da pessoa.
 */
export function CriteriaSheet({ target, onClose, onAdd }: Readonly<SheetProps>) {
  const symbol = target?.symbol ?? "";
  const query = useAssetCriteria(symbol, target?.market ?? "b3", target !== null, target?.assetClass);
  const data = query.data;
  const outside = data !== undefined && !data.in_portfolio;
  return (
    <Sheet
      open={target !== null}
      onClose={onClose}
      title={`${symbol}: o que o dado público responde`}
      description="Das suas perguntas ligadas a uma regra automática, o que o dado público responde, com o número, o período e a fonte de cada resposta."
      className="criteria-sheet"
      footer={
        <div className="criteria-sheet__actions">
          <a className="btn btn--soft" href={studyHref(symbol)} onClick={onClose}>
            Abrir a página do ativo
          </a>
          {outside && onAdd && (
            <MagneticButton variant="ghost" magnetic={false} onClick={() => onAdd(symbol)}>
              Adicionar à carteira
            </MagneticButton>
          )}
        </div>
      }
    >
      {query.isPending && <Skeleton height={220} />}
      {query.isError && (
        <p className="form-error" role="alert">
          Não consegui ler os seus critérios para este ativo agora. {errorMessage(query.error)}
        </p>
      )}
      {data && <SheetBody data={data} />}
    </Sheet>
  );
}
