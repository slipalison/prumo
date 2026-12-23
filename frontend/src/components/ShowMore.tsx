import { formatQuantity } from "../lib/format";
import type { ShowMoreControl } from "../lib/useShowMore";

/**
 * O pé da lista comprida: "Mostrar mais 30 · faltam 295" e "Mostrar todos". No
 * último trecho sobra um botão só, com o que falta; com tudo à vista, nada.
 */
export function ShowMore({ control }: Readonly<{ control: ShowMoreControl }>) {
  const { shown, total, step, more, all, pending } = control;
  const left = total - shown;
  if (left <= 0) return null;
  const partial = left > step;
  return (
    <div className="show-more" aria-busy={pending || undefined}>
      <button type="button" className="btn btn--ghost show-more__next" onClick={more}>
        Mostrar mais {formatQuantity(partial ? step : left, false)}
        {partial && <span className="show-more__left"> · faltam {formatQuantity(left, false)}</span>}
      </button>
      {partial && (
        <button type="button" className="link-btn" onClick={all}>
          Mostrar todos
        </button>
      )}
    </div>
  );
}
