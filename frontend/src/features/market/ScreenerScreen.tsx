import { useId, useMemo, useState } from "react";
import { AssetIcon } from "../../components/AssetIcon";
import { errorMessage } from "../../api/client";
import { useDeleteScreen, useSavedScreens, useSaveScreen, useScreen } from "../../api/market";
import type { Criteria, Facet, Indicator, MarketRow, SavedScreen, Universe } from "../../api/marketTypes";
import { DataTable, type DataColumn } from "../../components/DataTable";
import { HowToRead } from "../../components/HowToRead";
import { Page, PageHeader, Panel } from "../../components/Layout";
import { Segmented } from "../../components/Segmented";
import { Skeleton } from "../../components/Skeleton";
import { Term } from "../../components/Term";
import { TermById } from "../../components/TermText";
import { formatDay } from "../../lib/format";
import { navigate } from "../../lib/route";
import { useDebouncedValue } from "../../lib/useDebouncedValue";
import { useViewChoice } from "../../lib/viewChoice";
import { AddAssetSheet } from "../portfolio/AddAssetSheet";
import { choiceOf, criteriaOf, EMPTY, UNIVERSES, type Choice, type Sort } from "./criteria";
import { CriteriaCell, CriteriaSheet, type CriteriaTarget } from "./CriteriaParts";
import { CRITERIA_HOW, SCREEN_NOTICE, screenerYours } from "./criteriaStory";
import { IndicatorValue } from "./MarketParts";
import { screenerSubtitle, screenerTitle } from "./marketStory";
import { assetPath, criterionUnit, INDICATOR, INDICATORS, KIND_LABEL, LIST_LABEL, marked, UNIVERSE_LABEL } from "./marketText";
import "./market.css";

/** Ordem do filtro: a liquidez primeiro (o corte que a pessoa costuma pôr), depois as colunas. */
function filterOrder(universe: Universe): Indicator[] {
  return ["liquidity", ...INDICATORS[universe].filter((i) => i !== "liquidity")];
}

type RangeFieldProps = {
  indicator: Indicator;
  /** O critério leva a marca do termo (só o primeiro de cada termo no painel). */
  withTerm: boolean;
  draft: { min: string; max: string };
  includeMissing: boolean;
  onDraft: (draft: { min: string; max: string }) => void;
  onIncludeMissing: (on: boolean) => void;
};

/** Uma faixa: mínimo e máximo na unidade do indicador, e "incluir quem não tem o dado". */
function RangeField({ indicator, withTerm, draft, includeMissing, onDraft, onIncludeMissing }: Readonly<RangeFieldProps>) {
  const id = useId();
  const meta = INDICATOR[indicator];
  const unit = criterionUnit(indicator);
  return (
    <fieldset className="market-range">
      <legend className="field__label">
        <TermById id={withTerm ? meta.term : undefined}>{meta.long}</TermById>
      </legend>
      <div className="market-range__inputs">
        <input
          id={`${id}-min`}
          className="text-input market-range__input"
          inputMode="decimal"
          aria-label={`${meta.label} mínimo (${unit})`}
          placeholder="mín."
          value={draft.min}
          onChange={(event) => onDraft({ ...draft, min: event.target.value })}
        />
        <span className="market-range__to" aria-hidden="true">
          a
        </span>
        <input
          id={`${id}-max`}
          className="text-input market-range__input"
          inputMode="decimal"
          aria-label={`${meta.label} máximo (${unit})`}
          placeholder="máx."
          value={draft.max}
          onChange={(event) => onDraft({ ...draft, max: event.target.value })}
        />
        <span className="market-range__unit" aria-hidden="true">
          {unit}
        </span>
      </div>
      {indicator !== "price" && indicator !== "liquidity" && (
        <label className="market-range__missing">
          <input type="checkbox" checked={includeMissing} onChange={(event) => onIncludeMissing(event.target.checked)} />
          <span>Incluir quem não tem o dado</span>
        </label>
      )}
    </fieldset>
  );
}

type ListFieldProps = {
  label: string;
  options: readonly Facet[];
  chosen: readonly string[];
  onChange: (next: string[]) => void;
};

/** A escolha de setores (ou segmentos): uma lista para escolher e as escolhas como fichas que saem num toque. */
function ListField({ label, options, chosen, onChange }: Readonly<ListFieldProps>) {
  const id = useId();
  const left = options.filter((o) => !chosen.includes(o.name));
  return (
    <div className="field market-list">
      <label htmlFor={id} className="field__label">
        {label}
      </label>
      <select
        id={id}
        className="text-input"
        value=""
        onChange={(event) => {
          if (event.target.value) onChange([...chosen, event.target.value]);
        }}
      >
        <option value="">{left.length === 0 ? "Todas as opções escolhidas" : "Escolha para filtrar"}</option>
        {left.map((option) => (
          <option key={option.name} value={option.name}>
            {option.name} ({option.count})
          </option>
        ))}
      </select>
      {chosen.length > 0 && (
        <ul className="market-list__chosen" aria-label={`${label}: escolhidos`}>
          {chosen.map((name) => (
            <li key={name}>
              <button type="button" className="chip is-active market-list__chip" onClick={() => onChange(chosen.filter((c) => c !== name))}>
                {name}
                <span className="sr-only"> (tirar do filtro)</span>
                <span aria-hidden="true"> ×</span>
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

type SavedBarProps = {
  universe: Universe;
  current: Criteria;
  onApply: (screen: SavedScreen) => void;
};

/** Os filtros guardados da pessoa: aplicar, guardar o de agora com um nome, apagar. */
function SavedBar({ universe, current, onApply }: Readonly<SavedBarProps>) {
  const ids = { pick: useId(), name: useId() };
  const saved = useSavedScreens();
  const save = useSaveScreen();
  const remove = useDeleteScreen();
  const [picked, setPicked] = useState("");
  const [name, setName] = useState("");
  const screens = saved.data?.screens ?? [];
  const chosen = screens.find((s) => s.id === picked);
  const error = save.error ?? remove.error;
  return (
    <div className="market-saved">
      <div className="field">
        <label htmlFor={ids.pick} className="field__label">
          Filtros guardados
        </label>
        <select
          id={ids.pick}
          className="text-input"
          value={picked}
          onChange={(event) => {
            setPicked(event.target.value);
            const screen = screens.find((s) => s.id === event.target.value);
            if (screen) onApply(screen);
          }}
        >
          <option value="">{screens.length === 0 ? "Nenhum ainda" : "Aplicar um filtro guardado"}</option>
          {screens.map((screen) => (
            <option key={screen.id} value={screen.id}>
              {screen.name} ({UNIVERSE_LABEL[screen.criteria.universe].plural})
            </option>
          ))}
        </select>
      </div>
      {chosen && (
        <button
          type="button"
          className="link-btn link-btn--danger"
          onClick={() => remove.mutate(chosen.id, { onSuccess: () => setPicked("") })}
        >
          Apagar “{chosen.name}”
        </button>
      )}
      <form
        className="market-saved__form"
        onSubmit={(event) => {
          event.preventDefault();
          if (name.trim()) save.mutate({ name: name.trim(), criteria: current }, { onSuccess: () => setName("") });
        }}
      >
        <div className="field">
          <label htmlFor={ids.name} className="field__label">
            Guardar os critérios de agora ({UNIVERSE_LABEL[universe].plural})
          </label>
          <input id={ids.name} className="text-input" maxLength={60} placeholder="Nome do filtro" value={name} onChange={(e) => setName(e.target.value)} />
        </div>
        <button type="submit" className="btn btn--soft" disabled={!name.trim() || save.isPending}>
          Guardar
        </button>
      </form>
      {error && (
        <p className="form-error" role="alert">
          {errorMessage(error)}
        </p>
      )}
    </div>
  );
}

type TableProps = {
  universe: Universe;
  rows: readonly MarketRow[];
  sort: Sort;
  direction: "asc" | "desc";
  onSort: (key: Sort) => void;
  /** Abre a folha "De onde vem" de um papel. */
  onOpen: (symbol: string) => void;
  /** Critério ou ordem mudou e a tabela nova ainda não chegou: a de agora fica um tom abaixo. */
  refreshing: boolean;
};

/**
 * O cabeçalho que ordena. Com termo no glossário, o nome é o `Term` (abre a
 * explicação) e a seta ao lado é o botão de ordenar: um botão não vai dentro
 * de outro. Sem termo, o nome e a seta são o mesmo botão. O sentido de agora
 * vai em `aria-sort`.
 */
function SortHeader({
  label,
  title,
  term,
  sub,
  active,
  direction,
  onClick,
}: Readonly<{ label: string; title: string; term?: string; sub?: string; active: boolean; direction: "asc" | "desc"; onClick: () => void }>) {
  const arrow = (
    <span aria-hidden="true" className="market-sort__arrow">
      {sortArrow(active, direction)}
    </span>
  );
  if (!term) {
    return (
      <button type="button" className="market-sort" aria-label={title} onClick={onClick}>
        {label}
        {arrow}
      </button>
    );
  }
  return (
    <span className="market-sort market-sort--term">
      <Term id={term} align="end">
        {label}
      </Term>
      <button type="button" className="market-sort__button" aria-label={title} onClick={onClick}>
        {arrow}
      </button>
      {sub && <span className="market-sort__sub">{sub}</span>}
    </span>
  );
}

/** A seta do cabeçalho: o sentido da ordem na coluna ativa, ou a dupla nas outras. */
function sortArrow(active: boolean, direction: "asc" | "desc"): string {
  if (!active) return "↕";
  return direction === "asc" ? "▲" : "▼";
}

function sortState(active: boolean, direction: "asc" | "desc"): "ascending" | "descending" | "none" {
  if (!active) return "none";
  return direction === "asc" ? "ascending" : "descending";
}

/**
 * A coluna Seus critérios, a última (telas-f2-h § 3): o resumo da evidência
 * fecha a linha. Ordena só quando a pessoa toca no cabeçalho.
 */
function criteriaColumn(sort: Sort, direction: "asc" | "desc", onSort: (key: Sort) => void, onOpen: (symbol: string) => void): DataColumn<MarketRow> {
  return {
    key: "criteria",
    label: "Seus critérios",
    align: "end",
    header: (
      <SortHeader
        label="Seus critérios"
        sub="parte calculável"
        title="Ordenar por Seus critérios (aderência)"
        term="parte-calculavel"
        active={sort === "criteria"}
        direction={direction}
        onClick={() => onSort("criteria")}
      />
    ),
    sort: sortState(sort === "criteria", direction),
    cell: (row) =>
      row.criteria ? (
        <CriteriaCell criteria={row.criteria} symbol={row.symbol} onOpen={() => onOpen(row.symbol)} />
      ) : (
        <span className="criteria-cell__counts">nenhuma pergunta ligada</span>
      ),
  };
}

/** As colunas da tabela do rastreador, todas ordenáveis (o cabeçalho é um botão). */
function screenColumns(universe: Universe, sort: Sort, direction: "asc" | "desc", onSort: (key: Sort) => void): DataColumn<MarketRow>[] {
  const withTerm = marked(INDICATORS[universe]);
  const column = (key: Sort, label: string, title: string, term?: string): Pick<DataColumn<MarketRow>, "header" | "sort"> => ({
    header: <SortHeader label={label} title={title} term={term} active={sort === key} direction={direction} onClick={() => onSort(key)} />,
    sort: sortState(sort === key, direction),
  });
  return [
    {
      key: "symbol",
      label: "Ativo",
      rowHeader: true,
      ...column("symbol", "Ativo", "Ordenar pelo ticker"),
      cell: (row) => (
        <span className="market-asset market-asset--icon">
          <AssetIcon symbol={row.symbol} name={row.name} assetClass={row.kind === "fund" ? "br_reits" : "br_stocks"} size="sm" />
          <a className="market-asset__symbol" href={`#/${assetPath(row.symbol)}`}>
            {row.symbol}
          </a>
          <span className="market-asset__name">
            {row.name}
            {universe === "stocks" && row.sector && ` · ${row.sector}`}
            {row.kind === "unit" && ` · ${KIND_LABEL.unit}`}
            {row.in_portfolio && " · na carteira"}
            {row.followed && " · seguindo"}
          </span>
        </span>
      ),
    },
    // Nas ações, o setor vai sob o nome (a tabela de 13 indicadores cabe sem rolar de lado).
    ...(universe === "funds"
      ? [
          {
            key: "sector",
            label: "Tipo",
            ...column("sector", "Tipo", "Ordenar por tipo"),
            cell: (row: MarketRow) => row.sector ?? "—",
          },
          {
            key: "segment",
            label: "Segmento",
            ...column("segment", "Segmento", "Ordenar pelo segmento declarado"),
            cell: (row: MarketRow) => row.segment ?? "—",
            wideOnly: true,
          },
        ]
      : []),
    ...INDICATORS[universe].map(
      (indicator): DataColumn<MarketRow> => ({
        key: indicator,
        label: INDICATOR[indicator].label,
        align: "end",
        ...column(indicator, INDICATOR[indicator].label, `Ordenar por ${INDICATOR[indicator].long}`, withTerm.has(indicator) ? INDICATOR[indicator].term : undefined),
        cell: (row) => <IndicatorValue row={row} indicator={indicator} />,
      }),
    ),
  ];
}

/** A tabela inteira, com toda coluna ordenável; sem número vai para o fim. */
function ScreenTable({ universe, rows, sort, direction, onSort, onOpen, refreshing }: Readonly<TableProps>) {
  // Servidor de antes da coluna: as linhas vêm sem `criteria`, e a coluna não aparece.
  const withCriteria = rows.some((row) => row.criteria !== undefined);
  const columns = screenColumns(universe, sort, direction, onSort);
  return (
    <DataTable
      caption={`Rastreador de ${UNIVERSE_LABEL[universe].plural}`}
      columns={withCriteria ? [...columns, criteriaColumn(sort, direction, onSort, onOpen)] : columns}
      rows={rows}
      rowKey={(row) => row.symbol}
      className={refreshing ? "market-table is-refreshing" : "market-table"}
      empty="Nenhum papel passa nos critérios de agora. Afrouxe uma faixa ou marque “incluir quem não tem o dado”."
    />
  );
}

/**
 * Rastreador de ações e FIIs da B3 (`#/mercado/rastreador`): o universo
 * inteiro, filtrado pelos critérios da pessoa (faixas, setor, liquidez), numa
 * tabela inteira com todas as colunas ordenáveis. Nunca lista pronta de
 * "melhores", nota ou ranking (docs/mercado.md).
 */
export function ScreenerScreen() {
  const [universe, setUniverse] = useViewChoice<Universe>("mercado.tabela", UNIVERSES, "stocks");
  const [choice, setChoice] = useState<Choice>(EMPTY);
  const criteria = useMemo(() => criteriaOf(universe, choice), [universe, choice]);
  const applied = useDebouncedValue(criteria, 350);
  const screen = useScreen(applied);
  const data = screen.data;
  const lists = LIST_LABEL[universe];
  const update = (patch: Partial<Choice>) => setChoice((current) => ({ ...current, ...patch }));
  const criteriaTerms = marked(filterOrder(universe));
  const title = data ? screenerTitle(data.total, data.facets.universe, universe, applied) : `Rastreador de ${UNIVERSE_LABEL[universe].plural}`;
  const [opened, setOpened] = useState<CriteriaTarget | null>(null);
  const [adding, setAdding] = useState<string | null>(null);
  const yours = data ? screenerYours(data.rows) : null;

  return (
    <Page className="market">
      <PageHeader
        title="Que papéis da B3 passam nos seus critérios?"
        summary={data ? `${title}.` : undefined}
        info={
          <>
            Todas as ações e FIIs negociados na B3 nos últimos pregões, com os indicadores que o Prumo calcula dos balanços da CVM, dos proventos que a B3
            lista e do fechamento de cada pregão. Os filtros são critérios seus: o Prumo não escolhe por você nem monta lista pronta, e a ordem é a que
            você escolher. Indicador que não existe para o papel aparece como “—”, com o motivo, e só entra no filtro se você marcar.
          </>
        }
        infoLabel="Sobre o rastreador"
      />
      <Panel
        title="Seus critérios"
        actions={
          <Segmented
            label="Tabela"
            options={[
              { id: "stocks", label: "Ações" },
              { id: "funds", label: "FIIs" },
            ]}
            value={universe}
            onChange={(next) => {
              setUniverse(next);
              setChoice(EMPTY);
            }}
          />
        }
      >
        <div className="market-criteria">
          <div className="market-criteria__ranges">
            {filterOrder(universe).map((indicator) => (
              <RangeField
                key={`${universe}-${indicator}`}
                indicator={indicator}
                withTerm={criteriaTerms.has(indicator)}
                draft={choice.drafts[indicator] ?? { min: "", max: "" }}
                includeMissing={choice.includeMissing.includes(indicator)}
                onDraft={(draft) => update({ drafts: { ...choice.drafts, [indicator]: draft } })}
                onIncludeMissing={(on) =>
                  update({ includeMissing: on ? [...choice.includeMissing, indicator] : choice.includeMissing.filter((i) => i !== indicator) })
                }
              />
            ))}
          </div>
          <div className="market-criteria__lists">
            <ListField label={lists.sectors} options={data?.facets.sectors ?? []} chosen={choice.sectors} onChange={(sectors) => update({ sectors })} />
            <ListField label={lists.segments} options={data?.facets.segments ?? []} chosen={choice.segments} onChange={(segments) => update({ segments })} />
            {universe === "stocks" && (
              <label className="market-range__missing">
                <input type="checkbox" checked={choice.excludeRecovery} onChange={(event) => update({ excludeRecovery: event.target.checked })} />
                <span>
                  Tirar as empresas em <Term id="recuperacao-judicial">recuperação judicial</Term>
                </span>
              </label>
            )}
            <button type="button" className="link-btn" onClick={() => setChoice(EMPTY)}>
              Limpar os critérios
            </button>
          </div>
          <ScaleFilter choice={choice} onChange={update} />
          <SavedBar
            universe={universe}
            current={criteria}
            onApply={(saved) => {
              setUniverse(saved.criteria.universe);
              setChoice(choiceOf(saved.criteria));
            }}
          />
        </div>
      </Panel>
      <Panel
        title={title}
        subtitle={screenerSubtitle(data?.as_of ?? null)}
        info={
          data?.computed_at
            ? `Tabela montada em ${formatDay(data.computed_at)}, a partir do que o Prumo guarda (nada vai à rede na hora da tela). A seta ao lado do nome da coluna ordena; o nome sublinhado explica o indicador. Sem número vai para o fim. ${CRITERIA_HOW.tableInfo}`
            : `A seta ao lado do nome da coluna ordena; o nome sublinhado explica o indicador. Sem número vai para o fim. ${CRITERIA_HOW.tableInfo}`
        }
        infoLabel="Como ler a tabela"
      >
        <p className="criteria-note" role="note">
          {SCREEN_NOTICE}
        </p>
        {screen.isPending && <Skeleton height={240} />}
        {screen.isError && (
          <p className="form-error" role="alert">
            {errorMessage(screen.error)}
          </p>
        )}
        {data?.facets.universe === 0 && (
          <p className="data-table__empty">A tabela do mercado ainda está sendo montada (a primeira leitura dos pregões e dos emissores leva alguns minutos).</p>
        )}
        {data && data.facets.universe > 0 && (
          <ScreenTable
            universe={universe}
            rows={data.rows}
            sort={choice.sort}
            direction={choice.direction}
            refreshing={criteria !== applied || screen.isPlaceholderData}
            onSort={(key) =>
              update(choice.sort === key ? { direction: choice.direction === "asc" ? "desc" : "asc" } : { sort: key, direction: firstDirection(key) })
            }
            onOpen={(symbol) => setOpened({ symbol, market: "b3" })}
          />
        )}
        <HowToRead measures={CRITERIA_HOW.measures} scale={CRITERIA_HOW.scale} yours={yours ?? undefined} />
      </Panel>
      <CriteriaSheet
        target={opened}
        onClose={() => setOpened(null)}
        onAdd={(symbol) => {
          setOpened(null);
          setAdding(symbol);
        }}
      />
      <AddAssetSheet
        open={adding !== null}
        initialClass={universe === "funds" ? "br_reits" : "br_stocks"}
        initialSymbol={adding ?? undefined}
        onClose={() => setAdding(null)}
        onCreated={() => {
          setAdding(null);
          navigate("carteira");
        }}
      />
    </Page>
  );
}

/** Seus critérios abre do maior para o menor no primeiro toque (o sem dado vai para o fim nos dois sentidos); o resto, do menor. */
function firstDirection(key: Sort): "asc" | "desc" {
  return key === "criteria" ? "desc" : "asc";
}

type ScaleFilterProps = { choice: Choice; onChange: (patch: Partial<Choice>) => void };

/**
 * O grupo "Pelas suas perguntas (parte calculável)" do filtro: aderência e
 * cobertura mínimas, vazias por padrão (telas-f2-h § 3). Vão no filtro guardado,
 * como os outros critérios.
 */
function ScaleFilter({ choice, onChange }: Readonly<ScaleFilterProps>) {
  const ids = { adherence: useId(), coverage: useId() };
  return (
    <fieldset className="market-scale">
      <legend className="field__label">
        Pelas suas perguntas (<Term id="parte-calculavel">parte calculável</Term>)
      </legend>
      <div className="market-scale__fields">
        <div className="field">
          <label htmlFor={ids.adherence} className="field__label">
            Aderência mínima (%)
          </label>
          <input
            id={ids.adherence}
            className="text-input"
            inputMode="decimal"
            placeholder="vazio: sem corte"
            value={choice.adherenceMin}
            onChange={(event) => onChange({ adherenceMin: event.target.value })}
          />
        </div>
        <div className="field">
          <label htmlFor={ids.coverage} className="field__label">
            Cobertura mínima (%)
          </label>
          <input
            id={ids.coverage}
            className="text-input"
            inputMode="decimal"
            placeholder="vazio: sem corte"
            value={choice.coverageMin}
            onChange={(event) => onChange({ coverageMin: event.target.value })}
          />
        </div>
      </div>
    </fieldset>
  );
}
