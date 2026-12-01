import { pagePath, type NavArea, type NavPage } from "../app/navigation";
import { cx } from "../lib/cx";
import { useSlidingMark } from "../lib/useSlidingMark";

type SubNavProps = {
  area: NavArea;
  /** A página aberta agora. */
  current: NavPage;
};

/**
 * O segundo nível da navegação: as páginas da área de agora, com o nome de
 * cada uma à vista, no alto do conteúdo e no mesmo lugar em todo o app
 * (docs/design.md, "Navegação"). Estreita, a linha quebra em vez de rolar de
 * lado: todas as páginas ficam com o nome à vista. Área de uma página só não
 * tem o que escolher, e a linha não aparece.
 *
 * Numa área que não está na barra de baixo do celular, o nome da área abre a
 * linha (só no celular: no trilho ela já está marcada ao lado): sem isso a
 * pessoa não teria onde ler em que área está.
 *
 * O traço da página de agora desliza de uma aba à outra (`useSlidingMark`).
 * Ao trocar de área ele não voa: a lista é outra e o traço nasce no lugar.
 */
export function SubNav({ area, current }: Readonly<SubNavProps>) {
  const mark = useSlidingMark(current.id, area.id);
  if (area.pages.length < 2) return null;

  return (
    <nav className="subnav" aria-label={`Páginas de ${area.label}`}>
      {!area.primary && (
        <span className="eyebrow subnav__area" aria-hidden="true">
          {area.label}
        </span>
      )}
      <ul className="subnav__list">
        {area.pages.map((page) => {
          const active = page.id === current.id;
          return (
            <li key={page.id}>
              <a href={`#/${pagePath(area, page)}`} className={cx("subnav__link", active && "is-active")} aria-current={active ? "page" : undefined}>
                {active && <span ref={mark} className="subnav__indicator" />}
                {page.label}
              </a>
            </li>
          );
        })}
      </ul>
    </nav>
  );
}
