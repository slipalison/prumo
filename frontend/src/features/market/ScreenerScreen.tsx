import { useEffect, useId, useMemo, useState } from "react";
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
import { orderParams, type SortField as OrderField, type SortSpec, type SortState } from "../../lib/sort";
import { useTypingValue } from "../../lib/useDebouncedValue";
import { useServerSort, useSort, withCount, type SortControl } from "../../lib/useSort";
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

/** Como se ordena a tabela, no ⓘ "Como ler a tabela". */
const HOW_TO_SORT = "Ordene pelo cabeçalho ou em Ordenar por; o nome sublinhado explica o indicador. Sem número vai para o fim.";

/** A chave da ordem de cada tabela do rastreador (as colunas mudam entre Ações e FIIs). */
function screenSortId(universe: Universe): string {
  return universe === "funds" ? "mercado.rastreador.fiis" : "mercado.rastreador.acoes";
}

/**
 * A ordem do rastreador, feita no servidor (que já põe o sem dado no fim): o
 * padrão é o ticker, de A a Z. Os indicadores abrem do maior, como todo
 * número; o nome do campo é o por extenso ("Preço sobre lucro (P/L)"), que é o
 * que o "Ordenar por" e a seta de quem tem termo dizem.
 */
function screenSortSpec(universe: Universe): SortSpec<MarketRow> {
  const text = (key: string, label: string, value: (row: MarketRow) => string | null): OrderField<MarketRow> => ({ key, label, kind: "text", value });
  return {
    id: screenSortId(universe),
    defaultIs: { by: "symbol", dir: "asc" },
    fields: [
      text("symbol", "Ativo", (row) => row.symbol),
      ...(universe === "funds" ? [text("sector", "Tipo", (row) => row.sector), text("segment", "Segmento", (row) => row.segment)] : []),
      ...INDICATORS[universe].map(
        (indicator): OrderField<MarketRow> => ({ key: indicator, label: INDICATOR[indicator].long, kind: "number", value: (row) => row.values[indicator] }),
      ),
      { key: "criteria", label: "Seus critérios (aderência)", kind: "number", value: (row) => row.criteria?.adherence_percent },
    ],
  };
}

const PLAIN_SORTS: readonly Sort[] = ["symbol", "sector", "segment", "criteria"];

/** A chave do campo como o servidor a conhece; `null` para o que não é desta tabela. */
function screenSort(universe: Universe, key: string | undefined): Sort | null {
  return [...PLAIN_SORTS, ...INDICATORS[universe]].find((sort) => sort === key) ?? null;
}

/**
 * Os critérios com a ordem da tabela: sempre os dois parâmetros. A troca
 * Ações ↔ FIIs não espera (só a digitação espera), então os critérios já são
 * os da tabela da ordem.
 */
function withOrder(base: Criteria, sort: Sort | null, direction: "asc" | "desc" | undefined): Criteria {
  return sort && direction ? { ...base, sort, direction } : base;
}

type TableProps = {
  universe: Universe;
  rows: readonly MarketRow[];
  sort: SortControl<MarketRow>;
  /** Abre a folha "De onde vem" de um papel. */
  onOpen: (symbol: string) => void;
  /** Critério mudou e a tabela nova ainda não chegou: a de agora fica um tom abaixo. */
  refreshing: boolean;
};

/**
 * A coluna Seus critérios, a última (telas-f2-h § 3): o resumo da evidência
 * fecha a linha. Ordena só quando a pessoa toca no cabeçalho.
 */
function criteriaColumn(onOpen: (symbol: string) => void): DataColumn<MarketRow> {
  return {
    key: "criteria",
    label: "Seus critérios",
    align: "end",
    header: (
      <Term id="parte-calculavel" align="end">
        Seus critérios
      </Term>
    ),
    headerSub: "parte calculável",
    sortBy: "criteria",
    cell: (row) =>
      row.criteria ? (
        <CriteriaCell criteria={row.criteria} symbol={row.symbol} onOpen={() => onOpen(row.symbol)} />
      ) : (
        <span className="criteria-cell__counts">nenhuma pergunta ligada</span>
      ),
  };
}

/**
 * As colunas da tabela do rastreador, todas ordenáveis. Só o primeiro
 * indicador de cada termo leva a marca (o `Term`, com a seta ao lado); os
 * outros são texto, e o nome e a seta são um botão só.
 */
function screenColumns(universe: Universe): DataColumn<MarketRow>[] {
  const withTerm = marked(INDICATORS[universe]);
  return [
    {
      key: "symbol",
      label: "Ativo",
      rowHeader: true,
      sortBy: "symbol",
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
          { key: "sector", label: "Tipo", sortBy: "sector", cell: (row: MarketRow) => row.sector ?? "—" },
          { key: "segment", label: "Segmento", sortBy: "segment", cell: (row: MarketRow) => row.segment ?? "—", wideOnly: true },
        ]
      : []),
    ...INDICATORS[universe].map(
      (indicator): DataColumn<MarketRow> => ({
        key: indicator,
        label: INDICATOR[indicator].label,
        align: "end",
        sortBy: indicator,
        header: withTerm.has(indicator) ? (
          <Term id={INDICATOR[indicator].term} align="end">
            {INDICATOR[indicator].label}
          </Term>
        ) : (
          INDICATOR[indicator].label
        ),
        cell: (row) => <IndicatorValue row={row} indicator={indicator} />,
      }),
    ),
  ];
}

/** A tabela inteira, com toda coluna ordenável (no servidor); sem número vai para o fim. */
function ScreenTable({ universe, rows, sort, onOpen, refreshing }: Readonly<TableProps>) {
  // Servidor de antes da coluna: as linhas vêm sem `criteria`, e a coluna não aparece.
  const withCriteria = rows.some((row) => row.criteria !== undefined);
  const columns = screenColumns(universe);
  return (
    <DataTable
      caption={`Rastreador de ${UNIVERSE_LABEL[universe].plural}`}
      columns={withCriteria ? [...columns, criteriaColumn(onOpen)] : columns}
      rows={rows}
      rowKey={(row) => row.symbol}
      sorting={sort}
      busy={refreshing}
      className="market-table"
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
  // Só o que se digita espera (350 ms); clique, escolha e marca vão na hora e levam junto o que esperava.
  const [typing, setTyping] = useState(false);
  // A ordem é lembrada por tabela e vai ao servidor na hora, sem a espera da digitação.
  const spec = screenSortSpec(universe);
  const requested = useSort(spec, { count: 0, server: true });
  // O filtro guardado da outra tabela traz a ordem dele: vai no pedido da tabela nova e só fica
  // lembrada quando a lista dela chega (§ 6.5), pelo `set` logo depois da troca.
  const [carried, setCarried] = useState<{ universe: Universe; order: SortState } | null>(null);
  const carry = carried?.universe === universe ? carried : null;
  const order = orderParams(spec, carry ? carry.order : requested.state);
  const orderBy = screenSort(universe, order?.sort);
  const orderDirection = order?.direction;
  const filters = useMemo(() => criteriaOf(universe, choice), [universe, choice]);
  const applied = useTypingValue(filters, typing, 350);
  // O que vai ao servidor (critérios com a espera da digitação) e o que se guarda (o que está nos campos agora).
  const criteria = useMemo(() => withOrder(applied, orderBy, orderDirection), [applied, orderBy, orderDirection]);
  const screen = useScreen(criteria);
  useServerSort(requested, screen);
  useEffect(() => {
    if (!carry) return;
    requested.set(carry.order);
    setCarried(null);
  }, [carry, requested]);
  // A ordem que falha não tira a lista da tela: no quadro da falha, antes de a ordem voltar, fica a última que chegou.
  const [lastData, setLastData] = useState(screen.data);
  if (screen.data && screen.data !== lastData) setLastData(screen.data);
  const data = screen.data ?? (requested.pending ? lastData : undefined);
  // Há o que ordenar quando o universo inteiro (sem os critérios) tem duas linhas ou mais.
  const sort = withCount(requested, data?.facets.universe ?? 0);
  const lists = LIST_LABEL[universe];
  const update = (patch: Partial<Choice>, typed = false) => {
    setTyping(typed);
    setChoice((current) => ({ ...current, ...patch }));
  };
  const replace = (next: Choice) => {
    setTyping(false);
    setChoice(next);
  };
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
              replace(EMPTY);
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
                onDraft={(draft) => update({ drafts: { ...choice.drafts, [indicator]: draft } }, true)}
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
            <button type="button" className="link-btn" onClick={() => replace(EMPTY)}>
              Limpar os critérios
            </button>
          </div>
          <ScaleFilter choice={choice} onChange={(patch) => update(patch, true)} />
          <SavedBar
            universe={universe}
            current={withOrder(filters, orderBy, orderDirection)}
            onApply={(saved) => {
              const next = choiceOf(saved.criteria);
              // O filtro guardado traz a ordem dele, que passa a ser a lembrada da tabela quando a lista chega.
              const savedOrder = { by: next.sort, dir: next.direction };
              if (saved.criteria.universe === universe) sort.set(savedOrder);
              else setCarried({ universe: saved.criteria.universe, order: savedOrder });
              setUniverse(saved.criteria.universe);
              replace(next);
            }}
          />
        </div>
      </Panel>
      <Panel
        title={title}
        subtitle={screenerSubtitle(data?.as_of ?? null)}
        info={
          data?.computed_at
            ? `Tabela montada em ${formatDay(data.computed_at)}, a partir do que o Prumo guarda (nada vai à rede na hora da tela). ${HOW_TO_SORT} ${CRITERIA_HOW.tableInfo}`
            : `${HOW_TO_SORT} ${CRITERIA_HOW.tableInfo}`
        }
        infoLabel="Como ler a tabela"
      >
        <p className="criteria-note" role="note">
          {SCREEN_NOTICE}
        </p>
        {screen.isPending && <Skeleton height={240} />}
        {screen.isError && !requested.pending && (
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
            sort={sort}
            refreshing={filters !== applied || screen.isPlaceholderData}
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
