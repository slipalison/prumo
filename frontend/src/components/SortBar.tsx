import { useId } from "react";
import { cx } from "../lib/cx";
import { DEFAULT_CHOICE, defaultOptionLabel, directionParts, fieldOf, lowerFirst, optionLabel } from "../lib/sort";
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
 * - Estreito (contêiner até 560 px): "Ordenar por", o seletor e o sentido numa
 *   linha só, o sentido com a frase curta ("↓ Maior"; o nome acessível segue
 *   com a frase inteira). Quando nem assim cabe, o sentido desce para baixo
 *   do seletor, alinhado com ele: nunca sozinho embaixo do rótulo.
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
  const [lead, rest] = order && field ? directionParts(field, order.dir) : ["", ""];
  return (
    <div className={cx("sort-bar", className)}>
      {single ? (
        <span className="sort-bar__label">Ordenar por {lowerFirst(single.label)}</span>
      ) : (
        <label htmlFor={id} className="sort-bar__label">
          Ordenar por
        </label>
      )}
      <span className="sort-bar__controls">
        {!single && (
          <select id={id} className="sort-bar__select" value={order ? order.by : DEFAULT_CHOICE} onChange={(event) => sort.choose(event.target.value)}>
            {spec.defaultLabel !== undefined && <option value={DEFAULT_CHOICE}>{defaultOptionLabel(spec)}</option>}
            {spec.fields.map((option) => (
              <option key={option.key} value={option.key}>
                {optionLabel(spec, option)}
              </option>
            ))}
          </select>
        )}
        {order && field && (
          // O nome é a frase inteira; no estreito a tela mostra só o começo dela (o nome contém o que se vê).
          <button type="button" className="sort-bar__direction" aria-label={`Sentido: ${lead}${rest}`} onClick={sort.flip}>
            <span className="sort-bar__arrow sort-head__arrow" data-dir={order.dir} aria-hidden="true" />
            <span>
              {lead}
              {rest && <span className="sort-bar__rest">{rest}</span>}
            </span>
          </button>
        )}
      </span>
      {sort.failed && (
        <p className="sort-bar__error">
          Não deu para ordenar agora.{" "}
          <button type="button" className="link-btn sort-bar__retry" onClick={sort.retry}>
            Tentar de novo
          </button>
        </p>
      )}
      {/* A região de status nativa (`<output>`, papel `status`): fala sem interromper (`polite`) e diz a frase inteira (`atomic`). */}
      <output className="sr-only" aria-live="polite" aria-atomic="true">
        {sort.announcement}
      </output>
    </div>
  );
}
