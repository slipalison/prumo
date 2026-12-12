import { useEffect, useEffectEvent, useId, useState } from "react";
import { useContributionsOverview } from "../../api/contributions";
import type { ContributionFilters, ContributionPeriodKey, ContributionsOverview } from "../../api/contributionsTypes";
import { errorMessage } from "../../api/client";
import { useObjectives } from "../../api/objectivesQueries";
import type { Objective } from "../../api/objectivesTypes";
import type { Portfolio } from "../../api/types";
import { usePortfolioName, usePortfolioScope, useShowsPortfolioOfItems } from "../../app/portfolioScope";
import { GlassCard } from "../../components/GlassCard";
import { HowToReadToggle } from "../../components/HowToRead";
import { IconPlus } from "../../components/icons";
import { Grid, Page, PageHeader } from "../../components/Layout";
import { MagneticButton } from "../../components/MagneticButton";
import { Plumb } from "../../components/Plumb";
import { Segmented } from "../../components/Segmented";
import { ChartSkeleton, Skeleton } from "../../components/Skeleton";
import { CLASS_META } from "../../lib/assetClasses";
import { isoDay } from "../../lib/dates";
import { jumpTo } from "../../lib/jumpTo";
import { useMoney } from "../../lib/privacy";
import { todayIso } from "../ledger/kinds";
import { addressOf, CONTRIBUTIONS_PATH, customDatesError, hasFilter, readAddress, withoutFilters } from "./contributionsAddress";
import { CalendarPanel } from "./CalendarPanel";
import { ContributionsFilters, type FiltersUpdate } from "./ContributionsFilters";
import { ContributionsList } from "./ContributionsList";
import { DEFAULT_LIST, type ListState } from "./listState";
import { ContributionsStats } from "./ContributionsStats";
import { contributionsAnswer, openingOnlyAnswer, type AnswerPiece, type FilterNaming } from "./contributionsStory";
import type { ItemContext } from "./contributionsText";
import { DestinationPanel } from "./DestinationPanel";
import { LaunchBuySheet } from "./LaunchBuySheet";
import { MethodBlock } from "./MethodBlock";
import { RhythmPanel } from "./RhythmPanel";
import { SizesPanel } from "./SizesPanel";
import "./contributions.css";

const PERIODS: Array<{ id: ContributionPeriodKey; label: string }> = [
  { id: "month", label: "Mês" },
  { id: "ytd", label: "Ano atual" },
  { id: "12m", label: "12 meses" },
  { id: "2y", label: "2 anos" },
  { id: "5y", label: "5 anos" },
  { id: "all", label: "Tudo" },
  { id: "custom", label: "Datas" },
];

const LIST_ID = "todos-os-aportes";

/** O nome do filtro na resposta: a classe ou o ativo pelo nome, quando é o único; outros, "com esses filtros". */
function filterNaming(filters: ContributionFilters, assetName: string | null): FilterNaming {
  const any = hasFilter(filters);
  const others = filters.min !== undefined || filters.max !== undefined || (filters.origin?.length ?? 0) > 0;
  if (others) return { name: null, any };
  if (filters.symbol) return { name: filters.symbol, any };
  if (filters.asset_id) return { name: assetName, any };
  if (filters.asset_class) return { name: CLASS_META[filters.asset_class].label, any };
  return { name: null, any };
}

/** O nome do ativo do filtro por id (o ativo sem símbolo): o do explorador ou o da carteira; `null` sem filtro ou sem nome. */
function filteredAssetName(filters: ContributionFilters, overview: ContributionsOverview | undefined, portfolio: Portfolio): string | null {
  const id = filters.asset_id;
  if (!id) return null;
  return overview?.by_asset.find((a) => a.asset_id === id)?.display_name ?? portfolio.assets.find((a) => a.id === id)?.display_name ?? null;
}

/**
 * O recorte lido do endereço. Um link de outra tela com a página aberta chega
 * pelo `hashchange` e traz o recorte novo (`onExternal` volta a lista à
 * primeira página) ou abre a folha (`lancar=1`, que sai do endereço depois).
 * O recorte da página vai para o endereço sem entrada nova no histórico
 * (`replaceState`, que não dispara o `hashchange`): o endereço que a própria
 * página escreveu nunca volta como se fosse link de fora, e a troca feita logo
 * depois (a data de fim, depois da de início) não é desfeita por ele.
 */
function useAddressState(onExternal: () => void) {
  const [start] = useState(() => readAddress(window.location.hash));
  const [filters, setFilters] = useState<ContributionFilters>(start.filters);
  const [launching, setLaunching] = useState(start.launch);
  const follow = useEffectEvent(() => {
    const hash = window.location.hash;
    if (!hash.startsWith(CONTRIBUTIONS_PATH)) return;
    const next = readAddress(hash);
    if (addressOf(next.filters) !== addressOf(filters)) {
      setFilters(next.filters);
      onExternal();
    }
    if (next.launch) {
      setLaunching(true);
      window.history.replaceState(null, "", addressOf(next.filters));
    }
  });
  useEffect(() => {
    window.addEventListener("hashchange", follow);
    return () => window.removeEventListener("hashchange", follow);
  }, []);
  useEffect(() => {
    const target = addressOf(filters);
    if (window.location.hash !== target) window.history.replaceState(null, "", target);
  }, [filters]);
  return { filters, setFilters, launching, setLaunching };
}

/**
 * Carteira › Aportes (docs/design.md, "Carteira › Aportes"): quanto a pessoa
 * tem aportado, com que regularidade, para onde foi e o livro dos aportes.
 * Um aporte é o dia de compras numa carteira. A página é de leitura, com uma
 * escrita só: "Lançar compra", que abre o formulário do livro do ativo.
 * Período e filtros moram no endereço (`#/carteira/aportes?periodo=2y&classe=…`).
 */
export function ContributionsScreen({ portfolio }: Readonly<{ portfolio: Portfolio }>) {
  const showPortfolio = useShowsPortfolioOfItems();
  const { portfolios, selection } = usePortfolioScope();
  const nameOf = usePortfolioName();
  const objectives = useObjectives();
  const [list, setList] = useState<ListState>(DEFAULT_LIST);
  const { filters, setFilters, launching, setLaunching } = useAddressState(() => setList((current) => ({ ...current, page: 1 })));

  const today = todayIso();
  const datesError = customDatesError(filters, today);
  const overview = useContributionsOverview(filters, datesError === null);
  const data = overview.data;
  const money = useMoney();

  const changeFilters = (update: FiltersUpdate) => {
    setFilters((current) => (typeof update === "function" ? update(current) : update));
    setList((current) => ({ ...current, page: 1 }));
  };
  const choosePeriod = (period: ContributionPeriodKey) => {
    if (period !== "custom") {
      changeFilters((current) => ({ ...current, period, from: undefined, to: undefined }));
      return;
    }
    // "Datas" abre com o trecho que estava à vista.
    changeFilters((current) => ({ ...current, period, from: current.from ?? data?.period.from, to: current.to ?? data?.period.to ?? today }));
  };
  const showOpening = (since: string | null) => {
    // Saldo inicial de antes do período: Datas desde ele até hoje, com os mesmos filtros.
    if (since) changeFilters((current) => ({ ...current, period: "custom", from: since, to: data?.period.to ?? today }));
    setList((current) => ({ ...current, include: current.include.includes("opening") ? current.include : ["opening", ...current.include], page: 1 }));
    window.requestAnimationFrame(() => jumpTo(LIST_ID));
  };

  const single = selection?.kind === "all" ? null : portfolio;
  const portfolioName = showPortfolio ? (id: string) => nameOf(id) : null;
  const colorOf = (id: string) => {
    const index = portfolios.findIndex((p) => p.id === id);
    return `var(--cat-${(Math.max(index, 0) % 7) + 1})`;
  };
  const panelsPortfolios = showPortfolio ? { names: (id: string) => nameOf(id) ?? "Carteira", colorOf } : null;
  const context = itemContext(portfolio, portfolioName, objectives.data?.objectives ?? []);
  const assetName = filteredAssetName(filters, data, portfolio);

  const emptyBook = data?.first_buy === null && data.opening === null;
  const openingOnly = data?.first_buy === null && data.opening !== null;
  const busy = overview.isFetching && overview.isPlaceholderData;

  return (
    <Page className="contributions">
      <PageHeader
        title="Quanto você tem aportado?"
        info="Um aporte é o dia de compras numa carteira, pelo valor das compras com as taxas. As vendas, resgates e amortizações do mesmo período entram como retiradas, no aporte líquido. O saldo inicial e as transferências entre carteiras ficam fora. A página informa o que você fez; não diz quanto aportar."
        infoLabel="Sobre a tela Aportes"
        summary={<Answer overview={data} naming={filterNaming(filters, assetName)} openingOnly={openingOnly} money={money} />}
        actions={
          <>
            <Segmented className="period-picker contrib-period" label="Período" options={PERIODS} value={filters.period} onChange={choosePeriod} />
            {filters.period === "custom" && <DateRange filters={filters} today={today} error={datesError} onChange={changeFilters} />}
            <HowToReadToggle />
            <MagneticButton onClick={() => setLaunching(true)}>
              <IconPlus width={18} height={18} aria-hidden="true" /> Lançar compra
            </MagneticButton>
          </>
        }
      />

      {!emptyBook && <ContributionsFilters filters={filters} onChange={changeFilters} overview={data} assetName={assetName} />}

      <div className="contributions__body" aria-busy={busy || undefined}>
        {overview.isPending && !data && datesError === null && <Loading />}
        {overview.isError && !data && (
          <GlassCard as="section" className="state-card" role="alert">
            <h2 className="state-card__title">Não consegui carregar os números agora</h2>
            <p className="state-card__text">{errorMessage(overview.error)}</p>
            <MagneticButton onClick={() => void overview.refetch()}>Tentar de novo</MagneticButton>
          </GlassCard>
        )}
        {emptyBook && <EmptyBook onLaunch={() => setLaunching(true)} />}
        {openingOnly && (
          <GlassCard as="section" className="state-card">
            <h2 className="state-card__title">Os números chegam com a primeira compra</h2>
            <p className="state-card__text">
              O saldo inicial não conta como aporte. <a href="#/carteira/importar-b3">Importe as negociações da B3</a> para trazer as compras de
              antes, ou lance uma compra.
            </p>
          </GlassCard>
        )}
        {data && !emptyBook && !openingOnly && (
          <Loaded overview={data} filters={filters} onFilter={changeFilters} portfolioName={portfolioName} portfolios={panelsPortfolios} />
        )}
      </div>

      {data && !emptyBook && (
        <ContributionsList
          filters={filters}
          enabled={datesError === null}
          state={openingOnly && list.include.length === 0 ? { ...list, include: ["opening"] } : list}
          onState={setList}
          periodText={periodText(data)}
          context={context}
        />
      )}
      {data && !emptyBook && <MethodBlock overview={data} onShowOpening={showOpening} />}

      <LaunchBuySheet
        open={launching}
        onClose={() => setLaunching(false)}
        portfolio={single}
        preferred={filters.symbol ?? filters.asset_id}
        onBeforeSelect={() => window.history.replaceState(null, "", addressOf(filters, true))}
      />
    </Page>
  );
}

/** O que a lista precisa para escrever cada item: a carteira, o ativo da folha e o objetivo do caminho. */
function itemContext(portfolio: Portfolio, portfolioName: ItemContext["portfolioName"], objectives: readonly Objective[]): ItemContext {
  return {
    portfolioName,
    assetOf: (item) =>
      portfolio.assets.find((a) => (item.asset_id !== null && a.id === item.asset_id) || (item.symbol !== null && a.symbol === item.symbol)) ?? null,
    objectiveOf: (id) => (id ? (objectives.find((o) => o.id === id) ?? null) : null),
  };
}

function periodText(overview: ContributionsOverview): string {
  return `de ${isoDay(overview.period.from, true)} a ${isoDay(overview.period.to, true)}`;
}

type LoadedProps = {
  overview: ContributionsOverview;
  filters: ContributionFilters;
  onFilter: (update: FiltersUpdate) => void;
  portfolioName: ((id: string) => string | null) | null;
  portfolios: { names: (id: string) => string; colorOf: (id: string) => string } | null;
};

/** Números, Mês a mês com Para onde foi, Tamanho com Calendário; sem aporte no recorte, um aviso no lugar e o Calendário (a série inteira). */
function Loaded({ overview, filters, onFilter, portfolioName, portfolios }: Readonly<LoadedProps>) {
  const none = overview.totals.contributions === 0;
  const filtered = hasFilter(filters);
  return (
    <>
      {none ? (
        <GlassCard as="section" className="state-card contrib-none">
          <h2 className="state-card__title">Nenhum aporte nesse período{filtered ? " com esses filtros" : ""}</h2>
          <p className="state-card__text">O Calendário abaixo mostra todos os meses do livro.</p>
          <div className="contrib-none__actions">
            {filters.period !== "all" && (
              <button type="button" className="btn btn--ghost" onClick={() => onFilter((current) => ({ ...current, period: "all", from: undefined, to: undefined }))}>
                Ver o período inteiro
              </button>
            )}
            {filtered && (
              <button type="button" className="btn btn--ghost" onClick={() => onFilter((current) => withoutFilters(current))}>
                Limpar filtros
              </button>
            )}
          </div>
        </GlassCard>
      ) : (
        <ContributionsStats overview={overview} portfolioName={portfolioName} />
      )}
      {!none && (
        <Grid cols="main-aside" alignStart>
          <RhythmPanel overview={overview} portfolios={portfolios} />
          <DestinationPanel overview={overview} filters={filters} onFilter={(patch) => onFilter((current) => ({ ...current, ...patch }))} portfolios={portfolios} />
        </Grid>
      )}
      {none ? (
        <CalendarPanel overview={overview} />
      ) : (
        <Grid cols="aside-main" alignStart>
          <SizesPanel overview={overview} portfolioName={portfolioName} />
          <CalendarPanel overview={overview} />
        </Grid>
      )}
    </>
  );
}

type AnswerProps = { overview: ContributionsOverview | undefined; naming: FilterNaming; openingOnly: boolean; money: ReturnType<typeof useMoney> };

/** A resposta do topo: só com o dado (nunca frase inventada); "14 aportes" leva à lista. */
function Answer({ overview, naming, openingOnly, money }: Readonly<AnswerProps>) {
  if (!overview) return null;
  if (overview.first_buy === null && overview.opening === null) return null;
  if (openingOnly && overview.opening) return <>{openingOnlyAnswer(overview.opening)}</>;
  const pieces: AnswerPiece[] = contributionsAnswer(overview, naming, money);
  return (
    <>
      {pieces.map((piece) =>
        piece.key === "count" ? (
          <button key={piece.key} type="button" className="link-btn contrib-answer__count" onClick={() => jumpTo(LIST_ID)}>
            {piece.count}
          </button>
        ) : (
          <span key={piece.key}>{piece.text}</span>
        ),
      )}
    </>
  );
}

type DateRangeProps = {
  filters: ContributionFilters;
  today: string;
  error: { field: "from" | "to"; message: string } | null;
  onChange: (update: FiltersUpdate) => void;
};

/** "Datas": De e Até; o erro fica no campo, sem perguntar ao servidor. */
function DateRange({ filters, today, error, onChange }: Readonly<DateRangeProps>) {
  const ids = { from: useId(), to: useId(), error: useId() };
  const field = (key: "from" | "to", label: string) => (
    <div className="contrib-dates__field">
      <label htmlFor={ids[key]} className="field__label">
        {label}
      </label>
      <input
        id={ids[key]}
        type="date"
        className="text-input"
        max={today}
        value={filters[key] ?? ""}
        aria-invalid={error?.field === key || undefined}
        aria-describedby={error?.field === key ? ids.error : undefined}
        onChange={(event) => {
          const value = event.target.value || undefined;
          onChange((current) => ({ ...current, [key]: value }));
        }}
      />
    </div>
  );
  return (
    <fieldset className="contrib-dates">
      <legend className="sr-only">Datas do período</legend>
      {field("from", "De")}
      {field("to", "Até")}
      {error && (
        <p id={ids.error} className="form-error contrib-dates__error">
          {error.message}
        </p>
      )}
    </fieldset>
  );
}

function Loading() {
  return (
    <output className="contrib-loading" aria-label="Carregando os aportes">
      <Skeleton height={112} radius={22} />
      <div className="contrib-loading__grid">
        <ChartSkeleton height={260} />
        <Skeleton height={260} radius={22} />
      </div>
    </output>
  );
}

/** Nenhuma compra nem saldo inicial: o prumo esperando e os três caminhos por onde o aporte chega. */
function EmptyBook({ onLaunch }: Readonly<{ onLaunch: () => void }>) {
  return (
    <GlassCard as="section" className="state-card contrib-empty">
      <Plumb state="idle" size={84} label="Prumo esperando o primeiro aporte" />
      <h2 className="state-card__title">Nenhum aporte ainda</h2>
      <p className="state-card__text">
        Eles chegam de três jeitos: <a href="#/carteira/importar-b3">importando as negociações da B3</a>,{" "}
        <button type="button" className="link-btn" onClick={onLaunch}>
          lançando uma compra
        </button>{" "}
        ou <a href="#/aportar">registrando o que comprou no Aportar</a>.
      </p>
    </GlassCard>
  );
}
