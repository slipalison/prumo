import { useId, type ReactNode } from "react";
import type { CandidatesPage } from "../../api/basketTypes";
import { CountUp } from "../../components/CountUp";
import { IconCheck, IconSearch } from "../../components/icons";
import { Segmented } from "../../components/Segmented";
import { exclusionLabel } from "./basketStory";
import { ALWAYS_SHOWN, chipCounts, INCOME_LIST_LINE, rulerStatus } from "./rulerStory";
import type { RulerFilterState } from "./useRulerFilter";

/*
 * A barra de filtros da régua (design-engineer § 4; designer § 2.4): a busca,
 * os chips com contagem (ligados com ✓, a forma além da cor), a ordem à
 * direita; embaixo, a frase de quantos ficaram fora com "Ver todos os N" e os
 * motivos de fora num segundo grupo, mais quieto. Nada some sem contagem.
 */

const ORDER_OPTIONS = [
  { id: "rule" as const, label: "Pela regra da cesta" },
  { id: "symbol" as const, label: "Pelo ticker" },
];

type ChipProps = { on: boolean; count: number | null; onClick: () => void; children: ReactNode };

/** Um chip de mostrar: o texto, a contagem tabular e o ✓ quando ligado. */
function FilterChip({ on, count, onClick, children }: Readonly<ChipProps>) {
  return (
    <button type="button" className="ruler-chip" aria-pressed={on} onClick={onClick}>
      {on && <IconCheck width={14} height={14} aria-hidden="true" />}
      <span>{children}</span>
      {count !== null && <span className="ruler-chip__count">{count}</span>}
    </button>
  );
}

type Props = {
  page: CandidatesPage | undefined;
  state: RulerFilterState;
  income: boolean;
};

/** A busca, os chips e a ordem, numa linha que quebra. */
export function RulerFilterBar({ page, state, income }: Readonly<Props>) {
  const searchId = useId();
  const { filter } = state;
  const counts = page?.facets ? chipCounts(page.facets) : null;
  return (
    <div className="ruler-filters">
      <div className="ruler-search">
        <label htmlFor={searchId} className="sr-only">
          Achar um ativo: ticker ou nome
        </label>
        <IconSearch className="ruler-search__icon" width={16} height={16} aria-hidden="true" />
        <input
          id={searchId}
          className="ruler-search__input"
          type="search"
          placeholder="Buscar ticker ou nome"
          value={filter.q}
          onChange={(event) => state.setQuery(event.target.value)}
        />
      </div>
      <fieldset className="ruler-chips" aria-label="Mostrar">
        <FilterChip on={filter.answers === "without_no"} count={counts?.withoutNo ?? null} onClick={() => state.setAnswers(filter.answers !== "without_no")}>
          Sem nenhum Não
        </FilterChip>
        <FilterChip on={filter.payer === "paying"} count={counts?.paying ?? null} onClick={() => state.setPayer(filter.payer !== "paying")}>
          Pagam proventos
        </FilterChip>
        <FilterChip on={filter.holding === "in"} count={counts?.inPortfolio ?? null} onClick={() => state.setHolding(filter.holding === "in" ? "all" : "in")}>
          Na carteira
        </FilterChip>
        <FilterChip on={filter.holding === "out"} count={counts?.outside ?? null} onClick={() => state.setHolding(filter.holding === "out" ? "all" : "out")}>
          Fora da carteira
        </FilterChip>
      </fieldset>
      <Segmented className="ruler-order" label="Ordem da régua" options={ORDER_OPTIONS} value={filter.order} onChange={state.setOrder} />
      {income && filter.payer === "paying" && <p className="ruler-income">{INCOME_LIST_LINE}</p>}
    </div>
  );
}

/** A frase de quantos ficaram fora, com o número que muda contando, e o link que desfaz. */
export function RulerStatusLine({ page, state }: Readonly<Omit<Props, "income">>) {
  if (!page) return <p className="ruler-status-line" aria-live="polite" />;
  const status = rulerStatus(page, state.filter, state.isDefault, state.filter.reason ? exclusionLabel(state.filter.reason) : null);
  const [lead, ...rest] = status.text.split(" ");
  const number = Number(lead);
  const act = { all: state.showAll, reset: state.reset, clear: state.clear };
  return (
    <div className="ruler-status-block">
      <p className="ruler-status-line" aria-live="polite">
        {Number.isFinite(number) && lead !== "" ? (
          <>
            <strong className="ruler-status-line__number">
              <CountUp value={number} format={(n) => String(Math.round(n))} />
            </strong>{" "}
            {rest.join(" ")}
          </>
        ) : (
          status.text
        )}
        {status.action && (
          <>
            {" · "}
            <button type="button" className="link-btn" onClick={act[status.action.kind]}>
              {status.action.label}
            </button>
          </>
        )}
      </p>
      {state.filter.answers === "without_no" && state.filter.q.trim() === "" && state.filter.reason === null && <p className="ruler-always">{ALWAYS_SHOWN}</p>}
    </div>
  );
}

/** "Fora da cesta, por motivo:": os motivos em chips pequenos; tocar filtra (e mostra com ou sem Não). */
export function RulerReasons({ page, state }: Readonly<Omit<Props, "income">>) {
  const labelId = useId();
  const reasons = page?.facets?.reasons ?? [];
  if (reasons.length === 0) return null;
  const current = state.filter.reason;
  return (
    <div className="ruler-reasons">
      <span className="ruler-reasons__label" id={labelId}>
        Fora da cesta, por motivo:
      </span>
      <ul className="ruler-reasons__list" aria-labelledby={labelId}>
        {reasons.map((r) => (
          <li key={r.key}>
            <button type="button" className="basket-reason ruler-reason" aria-pressed={current === r.key} onClick={() => state.setReason(current === r.key ? null : r.key)}>
              <span className="basket-reason__count">{r.count}</span> {exclusionLabel(r.key)}
            </button>
          </li>
        ))}
      </ul>
    </div>
  );
}
