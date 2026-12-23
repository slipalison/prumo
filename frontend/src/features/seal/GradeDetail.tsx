import type { ReactNode } from "react";
import { IconChevronDown } from "../../components/icons";
import { GradeControl } from "./GradeControl";
import "./sealSettings.css";

type GradeDetailProps = {
  /** A conta da calculada, ou por que não há uma. */
  why: ReactNode;
  /** O que a tabela só mostra com largura. */
  facts?: string;
  /** Para onde a nota vale e o que ela põe de lado. */
  reach: string;
  control: Parameters<typeof GradeControl>[0];
};

/** A linha aberta de uma tabela de notas: o porquê à esquerda e a nota da pessoa à direita. */
export function GradeDetail({ why, facts, reach, control }: Readonly<GradeDetailProps>) {
  return (
    <div className="grade-detail">
      <div className="grade-detail__cols">
        {why && <div className="grade-detail__why">{why}</div>}
        <div className="grade-detail__own">
          <p className="stability__title">A sua nota</p>
          <p className="stability__text">{reach}</p>
          <GradeControl {...control} />
          {facts && <p className="grade-detail__facts">{facts}</p>}
        </div>
      </div>
    </div>
  );
}

type DetailToggleProps = {
  open: boolean;
  detailId: string;
  /** O que recebe a nota: "FORT3", "Bancos". */
  subject: string;
  onToggle: () => void;
  /** `give`: ninguém deu a nota ainda, e só a pessoa pode. */
  action: "swap" | "give";
};

const ACTION: Record<DetailToggleProps["action"], { text: string; name: string }> = {
  swap: { text: "Ver e trocar", name: "Ver e trocar a nota" },
  give: { text: "Dar a nota", name: "Dar a nota" },
};

/** O botão que abre a linha: o texto é a ação, e o nome para o leitor de tela diz de quem é a nota. */
export function DetailToggle({ open, detailId, subject, onToggle, action }: Readonly<DetailToggleProps>) {
  const { text, name } = ACTION[action];
  return (
    <button type="button" className="link-btn grade-toggle" aria-expanded={open} aria-controls={open ? detailId : undefined} aria-label={`${name} de ${subject}`} onClick={onToggle}>
      {text}
      <IconChevronDown width={16} height={16} className="grade-toggle__chevron" />
    </button>
  );
}
