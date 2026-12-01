import { useEffect } from "react";
import { hashQuery, useHash } from "../../lib/route";

/** A âncora do título de um grupo na página (o mapa de "Tudo" e o Glossário). */
export const groupAnchor = (id: string) => `grupo-${id}`;

/** Traz o grupo à vista e põe o foco no título dele (o leitor de tela lê onde chegou). */
function jumpTo(id: string): void {
  const target = document.getElementById(groupAnchor(id));
  target?.scrollIntoView({ block: "start" });
  target?.focus({ preventScroll: true });
}

/**
 * O grupo pedido no endereço (`?grupo=<id>`) vem à vista ao abrir a página e
 * quando o endereço muda: é o que faz do índice um link de verdade, que se
 * copia e se abre de fora (o `?termo=` do Glossário funciona do mesmo jeito).
 */
export function useGroupJump(): string | null {
  const wanted = hashQuery(useHash()).get("grupo");
  useEffect(() => {
    if (wanted) jumpTo(wanted);
  }, [wanted]);
  return wanted;
}

type GuideIndexProps = {
  /** O nome do índice para o leitor de tela: "Grupos do mapa". */
  label: string;
  /** O endereço da página, sem `#/`: "tudo", "tudo/glossario". */
  path: string;
  groups: ReadonlyArray<{ id: string; label: string }>;
};

/**
 * O índice de uma página longa de consulta (o mapa de "Tudo", o Glossário):
 * o nome de cada grupo, no alto, leva direto a ele. No celular essas páginas
 * têm de nove a dezoito telas de rolagem; sem o índice, o que está no fim só
 * se alcança rolando ou sabendo o nome para buscar (docs/design.md, "Tudo").
 */
export function GuideIndex({ label, path, groups }: Readonly<GuideIndexProps>) {
  return (
    <nav className="guide-index" aria-label={label}>
      <span className="guide-index__label" aria-hidden="true">
        Ir para
      </span>
      <ul className="guide-index__list">
        {groups.map((group) => (
          <li key={group.id}>
            {/* O clique também rola quando o endereço já é o do grupo (o navegador não avisa de um endereço igual). */}
            <a className="guide-index__link" href={`#/${path}?grupo=${group.id}`} onClick={() => jumpTo(group.id)}>
              {group.label}
            </a>
          </li>
        ))}
      </ul>
    </nav>
  );
}
