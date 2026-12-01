import { useEffect, useRef } from "react";
import { pagePath, type NavArea, type NavPage } from "../app/navigation";
import { cx } from "../lib/cx";

type SubNavProps = {
  area: NavArea;
  /** A página aberta agora. */
  current: NavPage;
};

/**
 * O segundo nível da navegação: as páginas da área de agora, com o nome de
 * cada uma à vista, no alto do conteúdo e no mesmo lugar em todo o app
 * (docs/design.md, "Navegação"). Uma linha só; estreita, rola de lado, com a
 * página de agora trazida à vista. Área de uma página só não tem o que
 * escolher, e a linha não aparece.
 *
 * Numa área que não está na barra de baixo do celular, o nome da área abre a
 * linha (só no celular: no trilho ela já está marcada ao lado): sem isso a
 * pessoa não teria onde ler em que área está.
 */
export function SubNav({ area, current }: Readonly<SubNavProps>) {
  const list = useRef<HTMLUListElement>(null);

  // Na linha que rola de lado (celular), a página aberta fica à vista.
  useEffect(() => {
    const row = list.current;
    const active = row?.querySelector<HTMLElement>("[aria-current='page']");
    if (!row || !active || row.scrollWidth <= row.clientWidth) return;
    row.scrollLeft = Math.max(active.offsetLeft - row.offsetLeft - 16, 0);
  }, [area.id, current.id]);

  if (area.pages.length < 2) return null;

  return (
    <nav className="subnav" aria-label={`Páginas de ${area.label}`}>
      {!area.primary && (
        <span className="eyebrow subnav__area" aria-hidden="true">
          {area.label}
        </span>
      )}
      <ul ref={list} className="subnav__list">
        {area.pages.map((page) => {
          const active = page.id === current.id;
          return (
            <li key={page.id}>
              <a href={`#/${pagePath(area, page)}`} className={cx("subnav__link", active && "is-active")} aria-current={active ? "page" : undefined}>
                {page.label}
              </a>
            </li>
          );
        })}
      </ul>
    </nav>
  );
}
