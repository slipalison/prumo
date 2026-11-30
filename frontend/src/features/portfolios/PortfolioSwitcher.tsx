import { AnimatePresence, motion } from "motion/react";
import { useEffect, useId, useRef, useState, type KeyboardEvent, type SVGProps } from "react";
import { selectionLabel, usePortfolioScope } from "../../app/portfolioScope";
import { ALL_PORTFOLIOS } from "../../api/scope";
import { IconCheck, IconChevronDown, IconSliders, IconWallet, Svg } from "../../components/icons";
import { cx } from "../../lib/cx";
import { DURATION } from "../../lib/motion";
import { navigate } from "../../lib/route";
import "./portfolios.css";

/** "Todas": as carteiras empilhadas. */
function IconLayers(props: Readonly<SVGProps<SVGSVGElement>>) {
  return (
    <Svg {...props}>
      <path d="m12 3 9 5-9 5-9-5 9-5Z" />
      <path d="m3 13 9 5 9-5" />
    </Svg>
  );
}

type Entry = { id: string; label: string; kind: "portfolio" | "all" | "manage" };

/**
 * O seletor de carteira, no topo da navegação: as carteiras ativas, "Todas" e
 * "Gerenciar carteiras…". Só aparece com duas carteiras ou mais (com uma, não
 * há o que escolher). Um botão de menu (`aria-haspopup="menu"`) com itens de
 * escolha única: setas, Home/End, Esc e Tab como num menu do sistema.
 */
export function PortfolioSwitcher() {
  const { portfolios, selection, select } = usePortfolioScope();
  const [open, setOpen] = useState(false);
  const buttonRef = useRef<HTMLButtonElement>(null);
  const menuRef = useRef<HTMLUListElement>(null);
  const rootRef = useRef<HTMLDivElement>(null);
  const menuId = useId();

  const current = selection?.kind === "all" ? ALL_PORTFOLIOS : selection?.portfolio.id;
  const entries: Entry[] = [
    ...portfolios.map((p): Entry => ({ id: p.id, label: p.name, kind: "portfolio" })),
    { id: ALL_PORTFOLIOS, label: "Todas", kind: "all" },
    { id: "manage", label: "Gerenciar carteiras…", kind: "manage" },
  ];

  // Ao abrir, o foco vai para a escolha de agora.
  useEffect(() => {
    if (!open) return;
    const items = [...(menuRef.current?.querySelectorAll<HTMLElement>("[role^='menuitem']") ?? [])];
    (items.find((item) => item.getAttribute("aria-checked") === "true") ?? items[0])?.focus();
  }, [open]);

  // Tocar fora fecha.
  useEffect(() => {
    if (!open) return undefined;
    const onPointer = (event: PointerEvent) => {
      if (!rootRef.current?.contains(event.target as Node)) setOpen(false);
    };
    document.addEventListener("pointerdown", onPointer);
    return () => document.removeEventListener("pointerdown", onPointer);
  }, [open]);

  if (portfolios.length < 2 || selection === null) return null;

  const close = (refocus: boolean) => {
    setOpen(false);
    if (refocus) buttonRef.current?.focus();
  };

  const choose = (entry: Entry) => {
    close(true);
    if (entry.kind === "manage") navigate("ajustes/carteiras");
    else if (entry.id !== current) select(entry.id);
  };

  const onMenuKey = (event: KeyboardEvent<HTMLUListElement>) => {
    const items = [...(menuRef.current?.querySelectorAll<HTMLElement>("[role^='menuitem']") ?? [])];
    const at = items.indexOf(document.activeElement as HTMLElement);
    const focus = (index: number) => items[(index + items.length) % items.length]?.focus();
    if (event.key === "ArrowDown") focus(at + 1);
    else if (event.key === "ArrowUp") focus(at - 1);
    else if (event.key === "Home") focus(0);
    else if (event.key === "End") focus(items.length - 1);
    else if (event.key === "Escape") close(true);
    else if (event.key === "Tab") close(false);
    else return;
    if (event.key !== "Tab") event.preventDefault();
  };

  const label = selectionLabel(selection);
  const CurrentIcon = selection.kind === "all" ? IconLayers : IconWallet;

  return (
    <div ref={rootRef} className="scope-switcher">
      <button
        ref={buttonRef}
        type="button"
        className={cx("scope-switcher__button", open && "is-open")}
        aria-haspopup="menu"
        aria-expanded={open}
        aria-controls={open ? menuId : undefined}
        aria-label={`Carteira: ${label}. Trocar de carteira`}
        onClick={() => setOpen((value) => !value)}
        onKeyDown={(event) => {
          if (event.key === "ArrowDown" && !open) {
            event.preventDefault();
            setOpen(true);
          }
        }}
      >
        <CurrentIcon className="scope-switcher__icon" width={18} height={18} aria-hidden="true" />
        <span className="scope-switcher__name">{label}</span>
        <IconChevronDown className="scope-switcher__chevron" width={14} height={14} aria-hidden="true" />
      </button>
      <AnimatePresence>
        {open && (
          <motion.ul
            ref={menuRef}
            id={menuId}
            role="menu"
            aria-label="Carteiras"
            className="scope-switcher__menu"
            initial={{ opacity: 0, y: -4 }}
            animate={{ opacity: 1, y: 0 }}
            exit={{ opacity: 0, y: -4 }}
            transition={{ duration: DURATION.fast }}
            onKeyDown={onMenuKey}
          >
            {entries.map((entry) => {
              const checked = entry.id === current;
              const separated = entry.kind !== "portfolio";
              return (
                <li key={entry.id} role="none" className={cx(separated && "scope-switcher__group")}>
                  <button
                    type="button"
                    role={entry.kind === "manage" ? "menuitem" : "menuitemradio"}
                    aria-checked={entry.kind === "manage" ? undefined : checked}
                    tabIndex={-1}
                    className={cx("scope-switcher__item", checked && "is-checked")}
                    onClick={() => choose(entry)}
                  >
                    {entry.kind === "manage" && <IconSliders width={16} height={16} aria-hidden="true" />}
                    {entry.kind === "all" && <IconLayers width={16} height={16} aria-hidden="true" />}
                    {entry.kind === "portfolio" && <IconWallet width={16} height={16} aria-hidden="true" />}
                    <span className="scope-switcher__item-label">{entry.label}</span>
                    {checked && <IconCheck className="scope-switcher__check" width={16} height={16} aria-hidden="true" />}
                  </button>
                </li>
              );
            })}
          </motion.ul>
        )}
      </AnimatePresence>
    </div>
  );
}
