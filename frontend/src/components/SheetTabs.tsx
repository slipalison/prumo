import type { KeyboardEvent, ReactNode } from "react";
import { cx } from "../../lib/cx";
import { useSlidingMark } from "../../lib/useSlidingMark";

type TabOption<T extends string> = { id: T; label: string };

type SheetTabsProps<T extends string> = {
  /** O nome do grupo para o leitor de tela ("Partes de KNRI11"). */
  label: string;
  /** O começo dos `id` das abas e dos painéis (`useId` de quem monta). */
  idBase: string;
  tabs: readonly TabOption<T>[];
  value: T;
  onChange: (tab: T) => void;
};

/** O `id` da aba e o do painel dela, para um apontar para o outro. */
const tabId = (idBase: string, tab: string) => `${idBase}-tab-${tab}`;
const panelId = (idBase: string, tab: string) => `${idBase}-panel-${tab}`;

/**
 * As abas de uma folha (o padrão de abas do WAI-ARIA): todas com o nome à
 * vista — a linha quebra em vez de rolar de lado, como a subnavegação —, uma
 * aberta por vez. Seta para a esquerda e para a direita andam entre as abas e
 * já abrem (Home e End vão às pontas); Tab sai da linha para o painel aberto.
 * O traço da aba aberta desliza da antiga para a nova (`useSlidingMark`, no
 * compositor), também quando a linha quebra e a aba está na linha de baixo.
 */
export function SheetTabs<T extends string>({ label, idBase, tabs, value, onChange }: Readonly<SheetTabsProps<T>>) {
  const mark = useSlidingMark(value, idBase);
  const move = (event: KeyboardEvent<HTMLButtonElement>) => {
    const index = tabs.findIndex((tab) => tab.id === value);
    const last = tabs.length - 1;
    const next: Record<string, number> = {
      ArrowRight: index === last ? 0 : index + 1,
      ArrowLeft: index === 0 ? last : index - 1,
      Home: 0,
      End: last,
    };
    const target = next[event.key];
    const tab = target === undefined ? undefined : tabs[target];
    if (!tab) return;
    event.preventDefault();
    onChange(tab.id);
    document.getElementById(tabId(idBase, tab.id))?.focus();
  };

  return (
    <div role="tablist" aria-label={label} className="sheet-tabs">
      {tabs.map((tab) => {
        const selected = tab.id === value;
        return (
          <button
            key={tab.id}
            id={tabId(idBase, tab.id)}
            type="button"
            role="tab"
            className={cx("sheet-tabs__tab", selected && "is-active")}
            aria-selected={selected}
            aria-controls={panelId(idBase, tab.id)}
            tabIndex={selected ? 0 : -1}
            onClick={() => onChange(tab.id)}
            onKeyDown={move}
          >
            {tab.label}
            {selected && <span ref={mark} className="sheet-tabs__indicator" aria-hidden="true" />}
          </button>
        );
      })}
    </div>
  );
}

type SheetTabPanelProps = {
  idBase: string;
  tab: string;
  active: boolean;
  className?: string;
  children: ReactNode;
};

/**
 * O painel de uma aba. Os fechados continuam montados (com `hidden`): o que a
 * pessoa começou a digitar num lançamento não se perde ao olhar outra aba, e
 * cada parte busca o dado dela uma vez, ao abrir a folha.
 */
export function SheetTabPanel({ idBase, tab, active, className, children }: Readonly<SheetTabPanelProps>) {
  return (
    <div
      id={panelId(idBase, tab)}
      role="tabpanel"
      aria-labelledby={tabId(idBase, tab)}
      hidden={!active}
      tabIndex={0}
      className={cx("sheet-tabs__panel", className)}
    >
      {children}
    </div>
  );
}
