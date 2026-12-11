import { useRef, useState } from "react";
import { AssetIcon } from "../../components/AssetIcon";
import { useBasketMembers } from "../../api/basket";
import type { StudyMember } from "../../api/basketTypes";
import type { AssetClass } from "../../api/types";
import { HowToRead } from "../../components/HowToRead";
import { IconInfo } from "../../components/icons";
import { Panel } from "../../components/Layout";
import { SortBar } from "../../components/SortBar";
import { orderKey, sortRows, type SortSpec } from "../../lib/sort";
import { useReorderGlide } from "../../lib/useReorderGlide";
import { useSort } from "../../lib/useSort";
import { CriteriaCell, CriteriaSheet, type CriteriaTarget } from "../market/CriteriaParts";
import { isSufficient, rangeText, studyHref } from "../market/criteriaStory";
import { studyEmpty, studyOrigin, studyTitle } from "../strategy/basketStory";
import { STUDY_NOTICE, studyLineNotice } from "./aportarStory";
import "../strategy/basket.css";

/*
 * "Para estudar" no Aportar (telas-f2-h § 2.2): os membros da cesta que estão
 * fora da carteira, sem valor em reais nem quantidade. O aviso de estudar vem
 * inteiro uma vez, acima da lista; cada membro é uma linha com a régua, o
 * intervalo da nota completa, a parte do aviso que é dele (quantas perguntas o
 * dado público responde) e o caminho para estudar e cadastrar (frente C,
 * 2026-12-09: antes, o aviso de três linhas e dois botões grandes se repetia
 * em cada membro). Nunca recebem no plano. Sem subtítulo: o aviso já diz que
 * só entram no plano depois de cadastrados e avaliados (revisão do designer,
 * P7, a mesma frase vinha duas vezes).
 */

type StudyPanelProps = {
  study: readonly StudyMember[];
  /** As classes da cesta do plano (para contar os membros quando ninguém está fora). */
  classes: readonly AssetClass[];
  objectiveId: string | null;
  /** O cadastro de sempre, que termina na nota do ativo. */
  onAdd: (member: StudyMember) => void;
};

/**
 * A ordem dos membros para estudar (docs/design.md, "Ordenar tabelas e
 * listas"): por padrão, a da cesta (a régua). A nota possível é o teto do
 * intervalo, como na Cesta.
 */
const STUDY_SORT: SortSpec<StudyMember> = {
  id: "aportar.para-estudar",
  defaultLabel: "na ordem da cesta",
  fields: [
    { key: "symbol", label: "Ativo", kind: "text", value: (member) => member.symbol },
    { key: "adherence", label: "Aderência", kind: "number", value: (member) => member.adherence_percent },
    { key: "full_score", label: "Nota possível", kind: "number", value: (member) => member.full_score_range[1] },
  ],
};

function StudyLine({ member, onOpen, onAdd }: Readonly<{ member: StudyMember; onOpen: () => void; onAdd: () => void }>) {
  const counts = { yes: (member.answered + member.calculable_score) / 2, no: (member.answered - member.calculable_score) / 2, no_data: member.rules - member.answered, out_of_scale: 0 };
  return (
    <li className="study-line" data-key={member.symbol}>
      <span className="study-line__asset">
        <AssetIcon symbol={member.symbol} name={member.name} assetClass={member.asset_class} size="sm" />
        <a className="study-line__symbol" href={studyHref(member.symbol)}>
          {member.symbol}
        </a>
        <span className="study-line__name" title={member.name}>
          {member.name}
        </span>
        <span className="study-line__origin">{studyOrigin(member)}</span>
      </span>
      <span className="study-line__criteria">
        <CriteriaCell
          criteria={{ ...counts, adherence_percent: member.adherence_percent, coverage_percent: 0, sufficient: isSufficient(counts), in_portfolio: false, full_score: null }}
          symbol={member.symbol}
          onOpen={onOpen}
        />
      </span>
      <span className="study-line__range">nota completa possível {rangeText(member.full_score_range)}</span>
      <p className="study-line__notice">{studyLineNotice(member.answered, member.questions)}</p>
      <span className="study-line__actions">
        <a className="link-btn" href={studyHref(member.symbol)}>
          Estudar
        </a>
        <button type="button" className="link-btn" onClick={onAdd}>
          Adicionar à carteira
        </button>
      </span>
    </li>
  );
}

export function StudyPanel({ study, classes, objectiveId, onAdd }: Readonly<StudyPanelProps>) {
  const [opened, setOpened] = useState<CriteriaTarget | null>(null);
  // Os membros de hoje, para a frase de quando ninguém está fora: só os membros (`status=members`), sem a régua inteira.
  const pages = useBasketMembers(classes, objectiveId, null, study.length === 0);
  const members = pages.reduce((sum, q) => sum + (q.data?.members ?? 0), 0);
  const sort = useSort(STUDY_SORT, { count: study.length });
  const ordered = sortRows(study, STUDY_SORT, sort.state);
  const list = useRef<HTMLOListElement>(null);
  useReorderGlide(list, sort.enabled ? STUDY_SORT.id : "", `${orderKey(sort.state)}#${ordered.map((member) => member.symbol).join(",")}`);
  return (
    <Panel title={study.length > 0 ? studyTitle(study) : "Para estudar"} className="study-panel">
      {study.length === 0 ? (
        <p className="muted">{studyEmpty(members)}</p>
      ) : (
        <>
          <p className="outside-notice study-notice">
            <IconInfo className="outside-notice__icon" width={16} height={16} aria-hidden="true" />
            <span className="outside-notice__text">{STUDY_NOTICE}</span>
          </p>
          <SortBar sort={sort} className="study-panel__sort" />
          <ol ref={list} className="study-lines">
            {ordered.map((member) => (
              <StudyLine
                key={member.symbol}
                member={member}
                onOpen={() => setOpened({ symbol: member.symbol, market: member.market, assetClass: member.asset_class })}
                onAdd={() => onAdd(member)}
              />
            ))}
          </ol>
        </>
      )}
      <HowToRead
        measures="Os membros da cesta que não estão na sua carteira, com o que o dado público responde das suas perguntas."
        scale="A parte calculável é só parte das perguntas; o intervalo diz até onde a nota completa pode ir depois que você responder todas."
      />
      <CriteriaSheet
        target={opened}
        onClose={() => setOpened(null)}
        onAdd={(symbol) => {
          const member = study.find((m) => m.symbol === symbol);
          setOpened(null);
          if (member) onAdd(member);
        }}
      />
    </Panel>
  );
}
