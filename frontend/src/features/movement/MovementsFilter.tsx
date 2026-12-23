import { useId, type ReactNode } from "react";
import type { MovementMarketOwned, Reading } from "../../api/movementTypes";
import { InfoTip } from "../../components/InfoTip";
import { Segmented } from "../../components/Segmented";
import { cx } from "../../lib/cx";
import { ListField } from "../market/ListField";
import { hasFilters, NO_FILTERS, type FilterCounts, type MovementFilters, type Side } from "./movementFilter";
import { countText, READING_LABEL, READINGS, UNUSUAL_READINGS } from "./movementText";
import { ReadingMark } from "./ReadingMark";
import { VOLUME_BAND_LABEL, VOLUME_BAND_TEXT, VOLUME_BANDS, type PeriodChoice, type VolumeBand } from "./pageStory";
import "./movements.css";

type Scope = "unusual" | "everyone";

const withCount = (label: string, count: number) => `${label} · ${countText(count)}`;

type ChipProps = Readonly<{ on: boolean; count: number; onToggle: () => void; children: ReactNode }>;

/** Uma ficha com a contagem; zerada, fica à vista e desligada (marcada, ainda se desmarca). */
function CountChip({ on, count, onToggle, children }: ChipProps) {
  return (
    <button type="button" className={cx("chip movements-filter__chip", on && "is-active")} aria-pressed={on} disabled={count === 0 && !on} onClick={onToggle}>
      {children}
      <span className="movements-filter__count">{countText(count)}</span>
    </button>
  );
}

const toggled = <T,>(list: readonly T[], item: T): T[] => (list.includes(item) ? list.filter((other) => other !== item) : [...list, item]);

/** As leituras que viram ficha: as fora do comum e, em "Todos", as outras ("Não negociou" soma em "Sem leitura"). */
const chipReadings = (everyone: boolean): readonly Reading[] => (everyone ? READINGS.filter((reading) => reading !== "no_trade") : UNUSUAL_READINGS);

type MovementsFilterProps = {
  filters: MovementFilters;
  onChange: (next: MovementFilters) => void;
  counts: FilterCounts;
  period: PeriodChoice;
  owned: MovementMarketOwned;
  /** O "Ordenar por" da lista, no fim da linha dos campos. */
  children?: ReactNode;
};

/**
 * Os filtros da lista, que valem juntos: cada contagem diz quantos papéis
 * aquele controle traria com os outros como estão. Nada aqui é lembrado: filtro
 * esquecido engana.
 */
export function MovementsFilter({ filters, onChange, counts, period, owned, children }: Readonly<MovementsFilterProps>) {
  const searchId = useId();
  const mineId = useId();
  const set = (over: Partial<MovementFilters>) => onChange({ ...filters, ...over });
  const setScope = (scope: Scope) => {
    const everyone = scope === "everyone";
    // As fichas que só existem em "Todos" saem junto: marcadas e invisíveis, esvaziariam a lista.
    set({ everyone, readings: everyone ? filters.readings : filters.readings.filter((reading) => UNUSUAL_READINGS.includes(reading)) });
  };
  const nobody = owned.covered === 0;
  return (
    <div className="movements-filter">
      <div className="movements-filter__row">
        <Segmented<Scope>
          label="Fora do comum ou todos"
          options={[
            { id: "unusual", label: withCount("Fora do comum", counts.unusual) },
            { id: "everyone", label: withCount("Todos", counts.everyone) },
          ]}
          value={filters.everyone ? "everyone" : "unusual"}
          onChange={setScope}
        />
        <Segmented<Side>
          label="Altas ou quedas"
          options={[
            { id: "both", label: "Altas e quedas" },
            { id: "up", label: withCount("Altas", counts.sides.up) },
            { id: "down", label: withCount("Quedas", counts.sides.down) },
          ]}
          value={filters.side}
          onChange={(side) => set({ side })}
        />
        <div className="movements-filter__mine">
          <button
            type="button"
            className="chip how-to-read-toggle"
            aria-pressed={filters.mine}
            aria-describedby={nobody ? mineId : undefined}
            disabled={nobody && !filters.mine}
            onClick={() => set({ mine: !filters.mine })}
          >
            Só os meus ativos{!nobody && ` · ${countText(counts.mine)}`}
          </button>
          {nobody && (
            <span id={mineId} className="movements-filter__hint">
              Você ainda não tem ações nem FIIs na carteira.
            </span>
          )}
        </div>
      </div>
      {period === "day" ? (
        <fieldset className="movements-filter__chips" aria-label="Filtrar por leitura">
          {chipReadings(filters.everyone).map((reading) => (
            <CountChip key={reading} on={filters.readings.includes(reading)} count={counts.readings[reading]} onToggle={() => set({ readings: toggled(filters.readings, reading) })}>
              <ReadingMark reading={reading} />
              {READING_LABEL[reading]}
            </CountChip>
          ))}
        </fieldset>
      ) : (
        <fieldset className="movements-filter__chips" aria-label="Filtrar pelo volume no período">
          <span className="movements-filter__chips-name" aria-hidden="true">
            Volume
          </span>
          {VOLUME_BANDS.map((band: VolumeBand) => (
            <CountChip key={band} on={filters.volumes.includes(band)} count={counts.volumes[band]} onToggle={() => set({ volumes: toggled(filters.volumes, band) })}>
              {VOLUME_BAND_LABEL[band]}
            </CountChip>
          ))}
          <InfoTip label="O que é cada faixa de volume">{VOLUME_BAND_TEXT}</InfoTip>
        </fieldset>
      )}
      <div className="movements-filter__fields">
        <ListField label="Setor" options={counts.sectors} chosen={filters.sectors} onChange={(sectors) => set({ sectors })} />
        <div className="field">
          <label htmlFor={searchId} className="field__label">
            Buscar papel
          </label>
          <input
            id={searchId}
            type="search"
            className="text-input"
            placeholder="Ticker ou nome"
            autoComplete="off"
            spellCheck={false}
            value={filters.search}
            onChange={(event) => set({ search: event.target.value })}
          />
        </div>
        <div className="movements-filter__tail">
          {hasFilters(filters) && (
            <button type="button" className="link-btn" onClick={() => onChange(NO_FILTERS)}>
              Limpar filtros
            </button>
          )}
          {children}
        </div>
      </div>
      {filters.search.trim() !== "" && <p className="movements-filter__hint">A busca procura em todas as leituras, não só no que está fora do comum.</p>}
    </div>
  );
}
