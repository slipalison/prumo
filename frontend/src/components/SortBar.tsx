import { useId } from "react";
import { cx } from "../lib/cx";
import { DEFAULT_CHOICE, defaultOptionLabel, directionPhrase, fieldOf, lowerFirst, optionLabel } from "../lib/sort";
import type { SortControl } from "../lib/useSort";

type SortBarProps<T> = {
  sort: SortControl<T>;
  className?: string;
};

/**
 * "Ordenar por" (docs/design.md, "Ordenar tabelas e listas"): sempre à vista,
 * em toda largura, acima da tabela ou da lista que controla, encostado no fim
 * da linha (dos filtros, quando há). Um `<select>` nativo com os campos e um
 * botão com o sentido em palavras; a ordem padrão é uma opção com nome
 * ("Padrão: …", ou o campo marcado "(padrão)"), e é por ela que se volta.
 *
 * - Caso B na ordem padrão: o botão de sentido some (o padrão tem sentido fixo).
 * - Um campo só, no caso A: "Ordenar por data" em texto, e o botão.
 * - Servidor: "Não deu para ordenar agora." com "Tentar de novo" quando falha.
 * - A região de status diz uma vez, a cada mudança feita pela pessoa,
 *   "Ordenado por Valor, maior primeiro."; ao abrir a tela, cala.
 *
 * Com menos de duas linhas (sem filtro), nada.
 */
export function SortBar<T>({ sort, className }: Readonly<SortBarProps<T>>) {
  const id = useId();
  if (!sort.enabled) return null;
  const { spec, order } = sort;
  const field = order ? fieldOf(spec, order.by) : undefined;
  const single = spec.defaultIs !== undefined && spec.fields.length === 1 ? spec.fields[0] : undefined;
  return (
    <div className={cx("sort-bar", className)}>
      {single ? (
        <span className="sort-bar__label">Ordenar por {lowerFirst(single.label)}</span>
      ) : (
        <span className="sort-bar__pick">
          <label htmlFor={id} className="sort-bar__label">
            Ordenar por
          </label>
          <select id={id} className="sort-bar__select" value={order ? order.by : DEFAULT_CHOICE} onChange={(event) => sort.choose(event.target.value)}>
            {spec.defaultLabel !== undefined && <option value={DEFAULT_CHOICE}>{defaultOptionLabel(spec)}</option>}
            {spec.fields.map((option) => (
              <option key={option.key} value={option.key}>
                {optionLabel(spec, option)}
              </option>
            ))}
          </select>
        </span>
      )}
      {order && field && (
        <button type="button" className="sort-bar__direction" onClick={sort.flip}>
          <span className="sort-bar__arrow sort-head__arrow" data-dir={order.dir} aria-hidden="true" />
          <span className="sr-only">Sentido: </span>
          {directionPhrase(field, order.dir)}
        </button>
      )}
      {sort.failed && (
        <p className="sort-bar__error">
          Não deu para ordenar agora.{" "}
          <button type="button" className="link-btn sort-bar__retry" onClick={sort.retry}>
            Tentar de novo
          </button>
        </p>
      )}
      <p role="status" className="sr-only">
        {sort.announcement}
      </p>
    </div>
  );
}
