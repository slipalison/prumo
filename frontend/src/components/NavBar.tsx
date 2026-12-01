import { usePortfolioScope } from "../app/portfolioScope";
import type { NavArea } from "../app/navigation";
import { ALL_AREA_ID, NAV_AREAS } from "../app/routes";
import { PortfolioSwitcher } from "../features/portfolios/PortfolioSwitcher";
import { cx } from "../lib/cx";
import { useMediaQuery } from "../lib/useMediaQuery";
import { useSlidingMark } from "../lib/useSlidingMark";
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

/** De onde a navegação vira trilho (o mesmo corte de `styles/navigation.css`). */
const RAIL_QUERY = "(min-width: 960px)";

/**
 * O primeiro nível da navegação: as áreas de `NAV_AREAS`, cada uma com o nome
 * à vista. Trilho à esquerda a partir de 960 px (a troca é só CSS), com todas;
 * no celular, a barra de baixo traz as seis principais (`primary`), todas com
 * o nome, e "Tudo" leva às outras. As páginas de cada área ficam na
 * subnavegação, no alto do conteúdo (`SubNav`).
 *
 * O destaque da área (a placa com o fio de prumo) escorrega de uma área à
 * outra. No celular, numa área que não está na barra, a placa fica em "Tudo"
 * (é por ela que se chegou), sem o fio e sem `aria-current`: quem diz a página
 * de agora é a subnavegação. Por isso o `NavBar` precisa saber se está no
 * trilho: a placa mora num item só, e o item escondido não pode levá-la. O olho dos valores fica junto do
 * tema, no canto. Com duas carteiras ou mais, o seletor de carteira fica junto
 * da marca, acima das áreas (no celular, no alto, ao lado dela).
 */
export function NavBar({ area, email, version }: Readonly<NavBarProps>) {
  const { portfolios, selection } = usePortfolioScope();
  const scoped = portfolios.length >= 2 && selection !== null;
  const current = AREAS.find((entry) => entry.id === area);
  const railed = useMediaQuery(RAIL_QUERY, true);
  const beyond = current !== undefined && !current.primary;
  const markedId = beyond && !railed ? ALL_AREA_ID : area;
  const mark = useSlidingMark(markedId);
  return (
    <nav className={cx("nav", scoped && "nav--scoped", beyond && "nav--beyond")} aria-label="Principal">
      <div className="nav__brand">
        <Logo />
        <PortfolioSwitcher />
      </div>
      <ul className="nav__list">
        {AREAS.map(({ id, label, Icon, primary }) => {
          const active = id === area;
          const marked = id === markedId;
          return (
            <li key={id} className={cx("nav__entry", !primary && "nav__entry--beyond", id === ALL_AREA_ID && "nav__entry--all")}>
              <a
                href={`#/${id}`}
                className={cx("nav__item", active && "is-active", marked && !active && "is-marked")}
                aria-current={active ? "page" : undefined}
              >
                {marked && <span ref={mark} className={cx("nav__indicator", !active && "nav__indicator--beyond")} />}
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
