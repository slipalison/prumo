import { motion } from "motion/react";
import { usePortfolioScope } from "../app/portfolioScope";
import type { NavArea } from "../app/navigation";
import { ALL_AREA_ID, NAV_AREAS } from "../app/routes";
import { PortfolioSwitcher } from "../features/portfolios/PortfolioSwitcher";
import { cx } from "../lib/cx";
import { SPRING } from "../lib/motion";
import { Logo } from "./Logo";
import { PrivacyToggle } from "./PrivacyToggle";
import { ThemeToggle } from "./ThemeToggle";

type NavBarProps = {
  /** A área aberta agora. */
  area: string;
  email?: string;
  version?: string;
};

const AREAS: readonly NavArea[] = NAV_AREAS;

/**
 * O primeiro nível da navegação: as áreas de `NAV_AREAS`, cada uma com o nome
 * à vista. Trilho à esquerda a partir de 960 px (a troca é só CSS), com todas;
 * no celular, a barra de baixo traz as cinco principais (`primary`), todas com
 * o nome, e "Tudo" leva às outras. As páginas de cada área ficam na
 * subnavegação, no alto do conteúdo (`SubNav`).
 *
 * O destaque da área escorrega. No celular, numa área que não está na barra, o
 * destaque fica em "Tudo" (é por ela que se chegou), sem `aria-current`: quem
 * diz a página de agora é a subnavegação. O olho dos valores fica junto do
 * tema, no canto. Com duas carteiras ou mais, o seletor de carteira fica junto
 * da marca, acima das áreas (no celular, no alto, ao lado dela).
 */
export function NavBar({ area, email, version }: Readonly<NavBarProps>) {
  const { portfolios, selection } = usePortfolioScope();
  const scoped = portfolios.length >= 2 && selection !== null;
  const current = AREAS.find((entry) => entry.id === area);
  return (
    <nav className={cx("nav", scoped && "nav--scoped", current && !current.primary && "nav--beyond")} aria-label="Principal">
      <div className="nav__brand">
        <Logo />
        <PortfolioSwitcher />
      </div>
      <ul className="nav__list">
        {AREAS.map(({ id, label, Icon, primary }) => {
          const active = id === area;
          return (
            <li key={id} className={cx("nav__entry", !primary && "nav__entry--beyond", id === ALL_AREA_ID && "nav__entry--all")}>
              <a
                href={`#/${id}`}
                className={cx("nav__item", active && "is-active")}
                aria-current={active ? "page" : undefined}
              >
                {active && (
                  <motion.span
                    layoutId="nav-indicator"
                    className="nav__indicator"
                    transition={SPRING.snappy}
                  />
                )}
                <Icon className="nav__icon" />
                <span className="nav__label">{label}</span>
              </a>
            </li>
          );
        })}
      </ul>
      <div className="nav__footer">
        <PrivacyToggle />
        <ThemeToggle />
        {email && <span className="nav__meta">{email}</span>}
        {version && <span className="nav__meta">v{version}</span>}
      </div>
    </nav>
  );
}
