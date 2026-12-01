import { jumpToGroup } from "./groupJump";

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
            <a className="guide-index__link" href={`#/${path}?grupo=${group.id}`} onClick={() => jumpToGroup(group.id)}>
              {group.label}
            </a>
          </li>
        ))}
      </ul>
    </nav>
  );
}
