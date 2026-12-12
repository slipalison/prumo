import { useEffect, useId, useRef, useState } from "react";
import type { ContributionFilters, ContributionOrigin, ContributionsOverview } from "../../api/contributionsTypes";
import { CONTRIBUTION_ORIGINS } from "../../api/contributionsTypes";
import type { AssetClass } from "../../api/types";
import { IconCheck } from "../../components/icons";
import { InfoTip } from "../../components/InfoTip";
import { MoneyInput } from "../../components/MoneyInput";
import { CLASS_META } from "../../lib/assetClasses";
import { cx } from "../../lib/cx";
import { plural } from "../../lib/format";
import { hasFilter, valueRangeError, withoutFilters } from "./contributionsAddress";
import { ORIGIN_LABEL } from "./contributionsText";

/** O tempo de digitar o valor antes de pedir de novo (um pedido por número, não por tecla). */
const VALUE_DEBOUNCE_MS = 450;

/** O filtro novo, ou a troca a partir do de agora (o valor digitado chega depois, com o filtro que estiver valendo). */
export type FiltersUpdate = ContributionFilters | ((current: ContributionFilters) => ContributionFilters);

type FiltersProps = {
  filters: ContributionFilters;
  onChange: (next: FiltersUpdate) => void;
  overview: ContributionsOverview | undefined;
  /** O nome do ativo do filtro por id (o ativo sem símbolo), para ele não sumir do campo. */
  assetName: string | null;
};

type Option = { value: string; label: string };

/** As classes com compra no período, mais a escolhida (para ela não sumir do campo). */
function classOptions(overview: ContributionsOverview | undefined, chosen: AssetClass | undefined): Option[] {
  const classes = new Set<AssetClass>((overview?.by_class ?? []).map((c) => c.asset_class));
  if (chosen) classes.add(chosen);
  return [...classes].map((c) => ({ value: c, label: CLASS_META[c].label })).sort((a, b) => a.label.localeCompare(b.label, "pt-BR"));
}

/** O valor de cada opção do Ativo: `s:` e o símbolo, ou `i:` e o id do ativo sem símbolo. */
const BY_SYMBOL = "s:";
const BY_ID = "i:";

function assetValue(filters: Pick<ContributionFilters, "symbol" | "asset_id">): string {
  if (filters.symbol) return BY_SYMBOL + filters.symbol;
  return filters.asset_id ? BY_ID + filters.asset_id : "";
}

/** O filtro que a opção escolhida liga (um tira o outro). */
function assetPatch(value: string): Pick<ContributionFilters, "symbol" | "asset_id"> {
  if (value.startsWith(BY_SYMBOL)) return { symbol: value.slice(BY_SYMBOL.length), asset_id: undefined };
  if (value.startsWith(BY_ID)) return { symbol: undefined, asset_id: value.slice(BY_ID.length) };
  return { symbol: undefined, asset_id: undefined };
}

/**
 * Os ativos com compra no período (da classe escolhida): pelo símbolo e, sem
 * símbolo, pelo nome (o filtro vai pelo id). O escolhido fica mesmo fora.
 */
function assetOptions(overview: ContributionsOverview | undefined, filters: ContributionFilters, assetName: string | null): Option[] {
  const options = new Map<string, string>();
  for (const a of overview?.by_asset ?? []) {
    if (filters.asset_class && a.asset_class !== filters.asset_class) continue;
    if (a.symbol) options.set(assetValue({ symbol: a.symbol }), a.symbol);
    else if (a.asset_id) options.set(assetValue({ asset_id: a.asset_id }), a.display_name);
  }
  const chosen = assetValue(filters);
  if (chosen && !options.has(chosen)) options.set(chosen, filters.symbol ?? assetName ?? "Ativo escolhido");
  return [...options.entries()].map(([value, label]) => ({ value, label })).sort((a, b) => a.label.localeCompare(b.label, "pt-BR", { numeric: true }));
}

/**
 * A linha de filtros (proposta § 4.2), no desenho dos filtros da Agenda:
 * Classe e Ativo (`<select>`), Origem (chips com a contagem de compras no
 * período) e o valor do aporte (de, até). Valem para a página inteira; com
 * qualquer um ligado, a linha de baixo diz quantos aportes sobraram e oferece
 * "Limpar filtros".
 */
export function ContributionsFilters({ filters, onChange, overview, assetName }: Readonly<FiltersProps>) {
  const ids = { cls: useId(), asset: useId(), origin: useId(), value: useId(), min: useId(), max: useId() };
  const set = (patch: Partial<ContributionFilters>) => onChange({ ...filters, ...patch });
  const toggleOrigin = (origin: ContributionOrigin) => {
    const now = new Set(filters.origin ?? []);
    if (now.has(origin)) now.delete(origin);
    else now.add(origin);
    set({ origin: now.size === 0 ? undefined : CONTRIBUTION_ORIGINS.filter((o) => now.has(o)) });
  };
  const filtered = hasFilter(filters);

  return (
    <section className="contrib-filters" aria-label="Filtros dos aportes">
      <div className="contrib-filters__row">
        <div className="field contrib-filters__select">
          <label htmlFor={ids.cls} className="field__label">
            Classe
          </label>
          <select
            id={ids.cls}
            className="text-input"
            value={filters.asset_class ?? ""}
            onChange={(event) => set({ asset_class: (event.target.value || undefined) as AssetClass | undefined, symbol: undefined, asset_id: undefined })}
          >
            <option value="">Todas as classes</option>
            {classOptions(overview, filters.asset_class).map((o) => (
              <option key={o.value} value={o.value}>
                {o.label}
              </option>
            ))}
          </select>
        </div>
        <div className="field contrib-filters__select">
          <label htmlFor={ids.asset} className="field__label">
            Ativo
          </label>
          <select id={ids.asset} className="text-input" value={assetValue(filters)} onChange={(event) => set(assetPatch(event.target.value))}>
            <option value="">Todos os ativos</option>
            {assetOptions(overview, filters, assetName).map((o) => (
              <option key={o.value} value={o.value}>
                {o.label}
              </option>
            ))}
          </select>
        </div>
        <div className="contrib-filters__origin">
          <span id={ids.origin} className="field__label">
            Origem
          </span>
          <fieldset className="chips" aria-labelledby={ids.origin}>
            {CONTRIBUTION_ORIGINS.map((origin) => {
              const on = filters.origin?.includes(origin) ?? false;
              const count = overview?.origins[origin];
              return (
                <button key={origin} type="button" className={cx("chip", "contrib-chip", on && "is-active")} aria-pressed={on} onClick={() => toggleOrigin(origin)}>
                  {on && <IconCheck aria-hidden="true" width={14} height={14} className="contrib-chip__check" />}
                  {ORIGIN_LABEL[origin]}
                  {count !== undefined && <span className="contrib-chip__count">{count}</span>}
                </button>
              );
            })}
          </fieldset>
        </div>
        <ValueRange filters={filters} onRange={(min, max) => onChange((current) => ({ ...current, min, max }))} ids={ids} />
      </div>
      {filtered && (
        <p className="contrib-filters__summary">
          <output className="contrib-filters__count">{filteredCount(overview)}</output>
          <button type="button" className="link-btn contrib-filters__clear" onClick={() => onChange(withoutFilters(filters))}>
            Limpar filtros
          </button>
          <InfoTip label="Como os filtros valem">
            O filtro vale para as compras; o aporte é o que sobra do dia. Com Fundos Imobiliários, a média por aporte é quanto você pôs em FIIs por
            aporte em que comprou FII. O valor do aporte filtra o dia inteiro, depois dos outros filtros.
          </InfoTip>
        </p>
      )}
    </section>
  );
}

/** "14 de 22 aportes com esses filtros" (enquanto o número não chega, a frase espera). */
function filteredCount(overview: ContributionsOverview | undefined): string {
  if (!overview) return "Contando os aportes…";
  const { contributions, contributions_unfiltered: all } = overview.totals;
  return `${contributions} de ${all} ${plural(all, ["aporte", "aportes"])} com esses filtros`;
}

type RangeProps = {
  filters: ContributionFilters;
  onRange: (min: number | undefined, max: number | undefined) => void;
  ids: { value: string; min: string; max: string };
};

/** "Valor do aporte": de e até, em dinheiro; zero é sem limite. Pede de novo quando a pessoa para de digitar. */
function ValueRange({ filters, onRange, ids }: Readonly<RangeProps>) {
  const [draft, setDraft] = useState({ min: filters.min ?? 0, max: filters.max ?? 0 });
  // Limpar filtros (ou o endereço) muda o valor por fora: o campo acompanha.
  const [seen, setSeen] = useState({ min: filters.min, max: filters.max });
  if (seen.min !== filters.min || seen.max !== filters.max) {
    setSeen({ min: filters.min, max: filters.max });
    setDraft({ min: filters.min ?? 0, max: filters.max ?? 0 });
  }
  const timer = useRef<number | undefined>(undefined);
  useEffect(() => () => window.clearTimeout(timer.current), []);
  const type = (patch: Partial<typeof draft>) => {
    const next = { ...draft, ...patch };
    setDraft(next);
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => onRange(next.min > 0 ? next.min : undefined, next.max > 0 ? next.max : undefined), VALUE_DEBOUNCE_MS);
  };
  const error = valueRangeError({ ...filters, min: draft.min || undefined, max: draft.max || undefined });
  const errorId = `${ids.value}-error`;
  return (
    <fieldset className="contrib-filters__value" aria-labelledby={ids.value} aria-describedby={error ? errorId : undefined}>
      <span id={ids.value} className="field__label">
        Valor do aporte <span className="contrib-filters__hint">· zero é sem limite</span>
      </span>
      <div className="contrib-filters__value-fields">
        <MoneyInput id={ids.min} label="De" value={draft.min} onChange={(min) => type({ min })} />
        <MoneyInput id={ids.max} label="Até" value={draft.max} onChange={(max) => type({ max })} />
      </div>
      {error && (
        <p id={errorId} className="form-error">
          {error}
        </p>
      )}
    </fieldset>
  );
}
