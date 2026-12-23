import { jumpToSection } from "../../lib/jumpTo";
import "./assetPage.css";

export type IndexItem = {
  /** O `id` do bloco (é o que recebe o foco). */
  id: string;
  label: string;
  /** O bloco que o contém e que monta perto da tela: sem o alvo no DOM ainda, o salto vai a ele primeiro. */
  within?: string;
};

/** Dois quadros: o bloco que acabou de receber o foco monta, e o alvo de dentro passa a existir. */
function afterMount(run: () => void) {
  requestAnimationFrame(() => requestAnimationFrame(run));
}

function go(item: IndexItem) {
  if (document.getElementById(item.id)) {
    jumpToSection(item.id);
    return;
  }
  if (!item.within) return;
  jumpToSection(item.within);
  afterMount(() => {
    if (document.getElementById(item.id)) jumpToSection(item.id);
  });
}

/**
 * O índice "Nesta página" (ativo/designer.md D1.3): uma linha de links de
 * texto com o nome de cada bloco, que leva ao bloco e põe o foco nele. Anda
 * dentro da página (não é a `SubNav`, que troca de página): menor, em tom
 * apagado, com o rótulo "Nesta página:". No celular quebra em vez de rolar de
 * lado. Sem índice o que está longe só se acha rolando; com ele, nada precisa
 * ser recolhido.
 */
export function PageIndex({ items }: Readonly<{ items: readonly IndexItem[] }>) {
  return (
    <nav aria-label="Nesta página" className="page-index">
      <span className="page-index__label" aria-hidden="true">
        Nesta página:
      </span>
      <ul className="page-index__list">
        {items.map((item) => (
          <li key={item.id}>
            <button type="button" className="page-index__link" onClick={() => go(item)}>
              {item.label}
            </button>
          </li>
        ))}
      </ul>
    </nav>
  );
}
