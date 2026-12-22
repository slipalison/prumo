import { Fragment, useEffect, useId, useMemo, useState } from "react";
import { AssetIcon } from "../../components/AssetIcon";
import { ApiError, errorMessage } from "../../api/client";
import { useDeleteScreen, useSavedScreens, useSaveScreen, useScreen } from "../../api/market";
import type { Criteria, Facet, Indicator, MarketRow, ReturnWindow, SavedScreen, ScreenPage, Universe } from "../../api/marketTypes";
import { DataTable, type DataColumn } from "../../components/DataTable";
import { HowToRead } from "../../components/HowToRead";
import { Page, PageHeader, Panel } from "../../components/Layout";
import { Segmented } from "../../components/Segmented";
import { Skeleton } from "../../components/Skeleton";
import { Term } from "../../components/Term";
import { Toggletip } from "../../components/Toggletip";
import { IconHistory } from "../../components/icons";
import { isoDay } from "../../lib/dates";
import { formatDay } from "../../lib/format";
import { navigate } from "../../lib/route";
import { orderParams, type SortField as OrderField, type SortSpec, type SortState } from "../../lib/sort";
import { useTypingValue } from "../../lib/useDebouncedValue";
import { useServerSort, useSort, withCount, type SortControl } from "../../lib/useSort";
import { useViewChoice } from "../../lib/viewChoice";
import { AddAssetSheet } from "../portfolio/AddAssetSheet";
import { SealFilter } from "../seal/SealFilter";
import { SealLevel } from "../seal/SealLevel";
import { AssetSealHead } from "../seal/AssetSealHead";
import { choiceOf, criteriaOf, EMPTY, UNIVERSES, type Choice, type Sort } from "./criteria";
import { CriteriaCell, CriteriaSheet, type CriteriaTarget } from "./CriteriaParts";
import { CRITERIA_HOW, SCREEN_NOTICE, screenerYours } from "./criteriaStory";
import { IndicatorValue } from "./MarketParts";
import { screenerSubtitle, screenerTitle } from "./marketStory";
import {
  assetPath,
  INDICATOR,
  INDICATORS,
  isReturnIndicator,
  KIND_LABEL,
  LIST_LABEL,
  marked,
  RETURN_INDICATORS,
  SCREEN_INDICATORS,
  stalePriceLabel,
  stalePriceTip,
  UNIVERSE_LABEL,
} from "./marketText";
import { RangeField } from "./RangeField";
import { ReturnGroup } from "./ReturnGroup";
import { BENCHMARK_PROBLEMS, excessNames, dateNote, pendingCount, pendingNotice, savedOptionLabel, type ExcessNames } from "./returnsText";
import { isLensRefusal, lensCriteria, useLensSettle, useReturnLens } from "./useReturnLens";
import { WideTable } from "./WideTable";
import "./market.css";

/**
 * Ordem do filtro: a liquidez primeiro (o corte que a pessoa costuma pôr),
 * depois as colunas. As três do retorno ficam no grupo delas, junto da
 * referência (`ReturnGroup`).
 */
function filterOrder(universe: Universe): Indicator[] {
  return ["liquidity", ...INDICATORS[universe].filter((i) => i !== "liquidity")];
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
              {savedOptionLabel(screen.name, screen.criteria)}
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

/** Onde está o selo na tabela, no fim do mesmo ⓘ. */
const HOW_SEAL = "O Selo Prumo fica embaixo do nome; a tabela não ordena por ele.";

/** Como se lê o retorno no período, no mesmo ⓘ. */
const HOW_RETURNS =
  "Valorização e retorno total vão do fechamento da data-base ao do pregão da tabela, com desdobramento, grupamento e bonificação ajustados; o " +
  "retorno total reinveste os proventos brutos (o JCP antes do imposto, como no DY) no fechamento da data ex. Papel com cisão ou resgate no " +
  "período fica sem número. Contra: o retorno total menos o da referência, em p.p.";

/** O fim do ⓘ "Como ler a tabela": a ordem, o retorno, os critérios e o selo. */
const HOW_TABLE = `${HOW_TO_SORT} ${HOW_RETURNS} ${CRITERIA_HOW.tableInfo} ${HOW_SEAL}`;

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
function screenSortSpec(universe: Universe, excess: ExcessNames): SortSpec<MarketRow> {
  const text = (key: string, label: string, value: (row: MarketRow) => string | null): OrderField<MarketRow> => ({ key, label, kind: "text", value });
  return {
    id: screenSortId(universe),
    defaultIs: { by: "symbol", dir: "asc" },
    fields: [
      text("symbol", "Ativo", (row) => row.symbol),
      ...(universe === "funds" ? [text("sector", "Tipo", (row) => row.sector), text("segment", "Segmento", (row) => row.segment)] : []),
      ...SCREEN_INDICATORS[universe].map(
        (indicator): OrderField<MarketRow> => ({
          key: indicator,
          // A Contra leva o nome da referência da tabela na tela ("Diferença para o Ibovespa (p.p.)").
          label: indicator === "excess_return" ? excess.sort : INDICATOR[indicator].long,
          kind: "number",
          value: (row) => row.values[indicator],
        }),
      ),
      { key: "criteria", label: "Seus critérios (aderência)", kind: "number", value: (row) => row.criteria?.adherence_percent },
    ],
  };
}

const PLAIN_SORTS: readonly Sort[] = ["symbol", "sector", "segment", "criteria"];

/** A chave do campo como o servidor a conhece; `null` para o que não é desta tabela. */
function screenSort(universe: Universe, key: string | undefined): Sort | null {
  return [...PLAIN_SORTS, ...SCREEN_INDICATORS[universe]].find((sort) => sort === key) ?? null;
}

/**
 * Os critérios com a ordem da tabela: sempre os dois parâmetros. A troca
 * Ações ↔ FIIs não espera (só a digitação espera), então os critérios já são
 * os da tabela da ordem.
 */
function withOrder(base: Criteria, sort: Sort | null, direction: "asc" | "desc" | undefined): Criteria {
  return sort && direction ? { ...base, sort, direction } : base;
}

/** O que as colunas do retorno precisam da tabela na tela: o nome da Contra e a janela comum. */
type ReturnsHead = { excess: ExcessNames; window: ReturnWindow | null | undefined };

type TableProps = {
  universe: Universe;
  rows: readonly MarketRow[];
  returns: ReturnsHead;
  /** Há filtro pelo Selo Prumo: a lista vazia lembra dele. */
  bySeal: boolean;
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
    // As contagens e a régua quebram na largura da coluna (a frase não estica a tabela).
    width: "10rem",
    cell: (row) =>
      row.criteria ? (
        <CriteriaCell criteria={row.criteria} symbol={row.symbol} onOpen={() => onOpen(row.symbol)} />
      ) : (
        <span className="criteria-cell__counts">nenhuma pergunta ligada</span>
      ),
  };
}

/**
 * O retorno numa célula: o número com sinal e, na Valorização da linha que
 * foge da janela comum, a data escrita embaixo ("desde 23/12/2025"), sem
 * botão (centenas de linhas virariam uma fila de paradas de teclado). Para o
 * leitor de tela, "+12,34%, desde 23/12/2025".
 */
function ReturnValue({ row, indicator, window }: Readonly<{ row: MarketRow; indicator: Indicator; window: ReturnWindow | null | undefined }>) {
  const note = indicator === "price_return" && row.values.price_return !== undefined ? dateNote(row.return_dates, window) : null;
  if (!note) return <IndicatorValue row={row} indicator={indicator} />;
  const pieces = notePieces(note);
  return (
    <span className="market-return">
      <IndicatorValue row={row} indicator={indicator} />
      <span className="sr-only">, </span>
      <span className="market-return__note">
        {pieces.map((piece, index) => (
          <Fragment key={piece}>
            {index > 0 && " "}
            <span className={pieces.length > 1 ? "market-return__piece" : undefined}>{piece}</span>
          </Fragment>
        ))}
      </span>
    </span>
  );
}

/**
 * O Preço numa célula: o número e, quando o fechamento ficou mais de 5
 * pregões atrás do da tabela (`stale_price`), a data escrita embaixo com o
 * relógio ("preço de 19/11"), nunca só a cor; tocar, focar ou passar o mouse
 * abre o porquê.
 */
function PriceValue({ row }: Readonly<{ row: MarketRow }>) {
  if (!row.stale_price) return <IndicatorValue row={row} indicator="price" />;
  return (
    <span className="market-return">
      <IndicatorValue row={row} indicator="price" />
      <Toggletip label={stalePriceLabel(row.price_date)} content={stalePriceTip(row.price_date)} className="market-stale" align="end">
        <IconHistory width={12} height={12} aria-hidden="true" />
        preço de {isoDay(row.price_date)}
      </Toggletip>
    </span>
  );
}

/** A célula de um indicador: o retorno com a data da linha, o preço com a marca do antigo, o resto só o número. */
function indicatorCell(indicator: Indicator, returns: ReturnsHead): DataColumn<MarketRow>["cell"] {
  if (isReturnIndicator(indicator)) return (row) => <ReturnValue row={row} indicator={indicator} window={returns.window} />;
  if (indicator === "price") return (row) => <PriceValue row={row} />;
  return (row) => <IndicatorValue row={row} indicator={indicator} />;
}

/**
 * "de 23/12/2025 a 05/12/2026" em duas partes que não quebram por dentro
 * ("de 23/12/2025", "a 05/12/2026"); a nota de uma data só quebra onde
 * precisar ("desde" / "23/12/2025").
 */
function notePieces(note: string): string[] {
  return note.split(/ (?=a \d)/);
}

/** O cabeçalho de um indicador: o `Term` do primeiro de cada termo; a Contra com o nome da referência. */
function indicatorHead(indicator: Indicator, withTerm: boolean, excess: ExcessNames): Pick<DataColumn<MarketRow>, "label" | "header" | "headerSub"> {
  const meta = INDICATOR[indicator];
  const label = indicator === "excess_return" ? excess.header : meta.label;
  const header = withTerm ? (
    <Term id={meta.term} align="end">
      {label}
    </Term>
  ) : (
    label
  );
  return { label, header, headerSub: indicator === "excess_return" ? excess.sub : undefined };
}

/**
 * As colunas da tabela do rastreador, todas ordenáveis. Só o primeiro
 * indicador de cada termo leva a marca (o `Term`, com a seta ao lado); os
 * outros são texto, e o nome e a seta são um botão só. O retorno no período
 * vem logo depois do Preço.
 */
function screenColumns(universe: Universe, returns: ReturnsHead, withSeal: boolean): DataColumn<MarketRow>[] {
  const withTerm = marked(SCREEN_INDICATORS[universe]);
  return [
    {
      key: "symbol",
      label: "Ativo",
      // O selo mora embaixo do nome, não numa coluna: o cabeçalho o apresenta, a seta ordena só pelo ativo.
      headerInfo: withSeal ? <AssetSealHead /> : undefined,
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
            {row.is_benchmark && " · referência"}
          </span>
          {row.seal && <SealLevel seal={row.seal} withReason />}
        </span>
      ),
    },
    // Nas ações, o setor vai sob o nome (a tabela cabe inteira a partir de 1920; abaixo, rola de lado com o Ativo preso).
    ...(universe === "funds"
      ? [
          // Tipo e segmento quebram em duas linhas na largura deles: a tabela dos FIIs cabe em 1440 sem rolar de lado.
          { key: "sector", label: "Tipo", sortBy: "sector", width: "6rem", cell: (row: MarketRow) => <span className="market-wrap">{row.sector ?? "—"}</span> },
          {
            key: "segment",
            label: "Segmento",
            sortBy: "segment",
            width: "8rem",
            cell: (row: MarketRow) => <span className="market-wrap">{row.segment ?? "—"}</span>,
            wideOnly: true,
          },
        ]
      : []),
    ...SCREEN_INDICATORS[universe].map(
      (indicator): DataColumn<MarketRow> => ({
        key: indicator,
        align: "end",
        sortBy: indicator,
        ...indicatorHead(indicator, withTerm.has(indicator), returns.excess),
        cell: indicatorCell(indicator, returns),
      }),
    ),
  ];
}

/** A tabela inteira, com toda coluna ordenável (no servidor); sem número vai para o fim. */
function ScreenTable({ universe, rows, returns, bySeal, sort, onOpen, refreshing }: Readonly<TableProps>) {
  // Servidor de antes da coluna: as linhas vêm sem `criteria`, e a coluna não aparece.
  const withCriteria = rows.some((row) => row.criteria !== undefined);
  // O mesmo para o selo: servidor de antes dele, cabeçalho de antes.
  const columns = screenColumns(universe, returns, rows.some((row) => row.seal));
  return (
    <WideTable>
      <DataTable
      caption={`Rastreador de ${UNIVERSE_LABEL[universe].plural}`}
      columns={withCriteria ? [...columns, criteriaColumn(onOpen)] : columns}
      rows={rows}
      rowKey={(row) => row.symbol}
      sorting={sort}
      busy={refreshing}
      className={universe === "funds" ? "market-table market-table--funds" : "market-table market-table--stocks"}
      empty={`Nenhum papel passa nos critérios de agora. ${bySeal ? "Marque outro nível do selo, afrouxe" : "Afrouxe"} uma faixa ou marque “incluir quem não tem o dado”.`}
      />
    </WideTable>
  );
}

/** A recusa de uma referência já vira a frase do grupo (e a escolha volta): não repete como erro da tabela. */
function isReferenceProblem(error: unknown): boolean {
  return error instanceof ApiError && (BENCHMARK_PROBLEMS as readonly string[]).includes(error.code);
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
  // Período e referências: fora dos critérios, vão no pedido na hora e ficam lembrados quando a tabela chega.
  const lens = useReturnLens(universe);
  const [lastData, setLastData] = useState<ScreenPage | undefined>(undefined);
  // Os nomes da coluna Contra são os da tabela na tela (a de antes, enquanto a nova não chega).
  const shownBenchmarks = lens.shown?.universe === universe ? lastData?.benchmarks : undefined;
  const excess = excessNames(universe, shownBenchmarks);
  // A ordem é lembrada por tabela e vai ao servidor na hora, sem a espera da digitação.
  const spec = screenSortSpec(universe, excess);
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
  const lensPart = useMemo(() => lensCriteria(lens.lens), [lens.lens]);
  const criteria = useMemo(() => ({ ...withOrder(applied, orderBy, orderDirection), ...lensPart }), [applied, orderBy, orderDirection, lensPart]);
  const screen = useScreen(criteria);
  useServerSort(requested, screen);
  useLensSettle(lens, screen);
  useEffect(() => {
    if (!carry) return;
    requested.set(carry.order);
    setCarried(null);
  }, [carry, requested]);
  // A ordem ou a referência que falha não tira a lista da tela: no quadro da falha, antes de o controle voltar, fica a última que chegou.
  if (screen.data && screen.data !== lastData) setLastData(screen.data);
  const data = screen.data ?? (requested.pending || lens.pending ? lastData : undefined);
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
  const withReturnRange = RETURN_INDICATORS.some((indicator) => applied.ranges?.[indicator] !== undefined);
  const pending = data ? pendingNotice(universe, pendingCount(data.rows, data.facets.returns_pending), data.facets.universe, withReturnRange) : null;
  const returnsView = data ? { universe, window: data.period, benchmarks: data.benchmarks, rows: data.rows } : undefined;

  return (
    <Page className="market">
      <PageHeader
        title="Que papéis da B3 passam nos seus critérios?"
        summary={data ? `${title}.` : undefined}
        info={
          <>
            Todas as ações e FIIs negociados na B3 nos últimos pregões, com os indicadores que o Prumo calcula dos balanços da CVM, dos proventos que a B3
            lista e do fechamento de cada pregão. O retorno no ano ou em 12 meses vem dos mesmos fechamentos e dos proventos que a B3 lista, comparado
            com o índice, o CDI, o papel ou o ETF que você escolher. Os filtros são critérios seus: o Prumo não escolhe por você nem monta lista pronta, e
            a ordem é a que você escolher. Indicador que não existe para o papel aparece como “—”, com o motivo, e só entra no filtro se você marcar.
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
          <ReturnGroup
            universe={universe}
            control={lens}
            window={lens.shown?.universe === universe ? lastData?.period : undefined}
            choice={choice}
            onDraft={(indicator, draft) => update({ drafts: { ...choice.drafts, [indicator]: draft } }, true)}
            onIncludeMissing={(indicator, on) =>
              update({ includeMissing: on ? [...choice.includeMissing, indicator] : choice.includeMissing.filter((i) => i !== indicator) })
            }
          />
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
          <SealFilter universe={universe} facets={data?.facets} chosen={choice.seals} onChange={(seals) => update({ seals })} />
          <ScaleFilter choice={choice} onChange={(patch) => update(patch, true)} />
          <SavedBar
            universe={universe}
            current={{ ...withOrder(filters, orderBy, orderDirection), ...lensPart }}
            onApply={(saved) => {
              const next = choiceOf(saved.criteria);
              // O período e as referências do filtro passam a ser os lembrados quando a tabela deles chega.
              lens.applySaved(saved);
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
        subtitle={screenerSubtitle(data?.as_of ?? null, returnsView)}
        info={
          data?.computed_at
            ? `Tabela montada em ${formatDay(data.computed_at)}, a partir do que o Prumo guarda (nada vai à rede na hora da tela). ${HOW_TABLE}`
            : HOW_TABLE
        }
        infoLabel="Como ler a tabela"
      >
        <p className="criteria-note" role="note">
          {SCREEN_NOTICE}
        </p>
        {pending && (
          <p className="criteria-note" role="note">
            {pending}
          </p>
        )}
        {screen.isPending && <Skeleton height={240} />}
        {screen.isError && !requested.pending && !isReferenceProblem(screen.error) && !(lens.pending && isLensRefusal(screen.error)) && (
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
            returns={{ excess, window: data.period }}
            bySeal={(applied.seals?.length ?? 0) > 0}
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
