import { useId, useRef, useState, type ReactNode } from "react";
import { RULER_PAGE_SIZE, SEARCH_DEBOUNCE_MS, useBasketMembers, useBasketRuler, useBasketSettings, useSaveBasketSettings } from "../../api/basket";
import { RULE_ORDER, type BasketSettings, type Candidate, type CandidatesPage, type RulerFilter } from "../../api/basketTypes";
import { errorMessage } from "../../api/client";
import { useObjectives } from "../../api/objectivesQueries";
import type { Objective } from "../../api/objectivesTypes";
import { mixParam } from "../../api/strategy";
import { useStrategies } from "../../api/strategyQueries";
import type { StrategiesResponse, StrategyClassShare } from "../../api/strategyTypes";
import { ASSET_CLASSES, type AssetClass } from "../../api/types";
import { GlassCard } from "../../components/GlassCard";
import { HowToRead, HowToReadToggle } from "../../components/HowToRead";
import { IconArrowRight } from "../../components/icons";
import { Page, PageHeader, Panel } from "../../components/Layout";
import { MagneticButton } from "../../components/MagneticButton";
import { Segmented } from "../../components/Segmented";
import { Skeleton } from "../../components/Skeleton";
import { useToast } from "../../components/toastContext";
import { listedName } from "../../lib/objectives";
import { useMoney } from "../../lib/privacy";
import { replaceHash } from "../../lib/historyEntry";
import { hashQuery, navigate } from "../../lib/route";
import { orderParams } from "../../lib/sort";
import { useMediaQuery } from "../../lib/useMediaQuery";
import { useDebouncedValue } from "../../lib/useDebouncedValue";
import { useServerSort, useSort, withCount, type ServerSortQuery } from "../../lib/useSort";
import { useViewChoice } from "../../lib/viewChoice";
import { AddAssetSheet } from "../portfolio/AddAssetSheet";
import { CriteriaSheet, type CriteriaTarget } from "../market/CriteriaParts";
import { CRITERIA_HOW, EMPTY_STUDY_LIST, SEC_OFF_PANEL, TABLE_OUTSIDE_NOTICE } from "../market/criteriaStory";
import { BasketRule } from "./BasketRule";
import { BASKET_CLASSES, basketClassTitle, basketYours, membersLine } from "./basketStory";
import { classCountLabel, effectiveFilter, parseShares, rulerSummary, strategiesHref } from "./rulerStory";
import { RulerFilterBar, RulerReasons, RulerStatusLine } from "./RulerFilters";
import { RULER_SORT } from "./rulerSort";
import { RulerPager, RulerTable } from "./RulerTable";
import { defaultShares, pathClassName, STUDY_LABEL } from "./strategyStory";
import { useRulerFilter } from "./useRulerFilter";
import "./basket.css";

/*
 * Planejar › Cesta (brief de 2026-12-09, decisões do coordenador): a régua
 * dos seus critérios em cada classe, que saiu de Estratégias para ter página
 * própria. No alto, os membros da cesta e a regra; embaixo, a régua de uma
 * classe por vez (o seletor diz quantas passam em cada uma), com filtros e
 * paginação nomeada de 50. Para estudar, não é recomendação: quem está fora
 * da carteira leva o aviso uma vez, acima da tabela, e o "Estudar" na linha.
 */

const TITLE = "Que ativos passam nos seus critérios?";

/** As classes da cesta pelo endereço (`?cesta=br_stocks:60,br_reits:40`), se a pessoa escolheu outras. */
function sharesFromAddress(): StrategyClassShare[] | null {
  return parseShares(hashQuery(window.location.hash).get("cesta"));
}

/** O objetivo do endereço, se ainda está na lista; senão o primeiro. */
function objectiveFromAddress(objectives: readonly Objective[]): string | null {
  const wanted = hashQuery(window.location.hash).get("objetivo");
  return objectives.find((o) => o.id === wanted)?.id ?? objectives[0]?.id ?? null;
}

/** Guarda objetivo e classes no endereço, sem entrada nova no histórico: o link copiado abre na mesma cesta. */
function rememberAddress(objectiveId: string, shares: readonly StrategyClassShare[] | null) {
  const query = new URLSearchParams({ objetivo: objectiveId });
  if (shares && shares.length > 0) query.set("cesta", mixParam(shares));
  replaceHash(`#/planejar/cesta?${query.toString()}`);
}

export function BasketScreen() {
  const objectives = useObjectives();
  const active = (objectives.data?.objectives ?? []).filter((o) => o.status === "active");
  return (
    <Page className="basket-page">
      {objectives.isPending && (
        <>
          <PageHeader title={TITLE} />
          <Skeleton height={420} radius={22} />
        </>
      )}
      {objectives.isError && (
        <>
          <PageHeader title={TITLE} />
          <GlassCard as="section" className="state-card" role="alert">
            <h2 className="state-card__title">Não consegui carregar os objetivos</h2>
            <p className="state-card__text">{errorMessage(objectives.error)}</p>
            <MagneticButton onClick={() => void objectives.refetch()}>Tentar de novo</MagneticButton>
          </GlassCard>
        </>
      )}
      {objectives.data && active.length === 0 && (
        <>
          <PageHeader title={TITLE} />
          <GlassCard as="section" className="state-card">
            <h2 className="state-card__title">Nenhum objetivo em andamento</h2>
            <p className="state-card__text">A cesta segue as classes de um objetivo. Crie um objetivo para ver a régua dos seus critérios.</p>
            <MagneticButton onClick={() => navigate("planejar/objetivos")}>
              Criar um objetivo <IconArrowRight />
            </MagneticButton>
          </GlassCard>
        </>
      )}
      {active.length > 0 && <Loaded objectives={active} />}
    </Page>
  );
}

function Loaded({ objectives }: Readonly<{ objectives: Objective[] }>) {
  const money = useMoney();
  const narrow = useMediaQuery("(max-width: 640px)");
  const selectId = useId();
  const [chosenId, setChosenId] = useState<string>(() => objectiveFromAddress(objectives) ?? objectives[0]?.id ?? "");
  const chosen = objectives.find((o) => o.id === chosenId) ?? objectives[0];
  if (!chosen) return null;
  const pick = (id: string) => {
    setChosenId(id);
    rememberAddress(id, null);
  };
  const options = objectives.map((o) => ({ id: o.id, label: listedName(o, objectives, money) }));
  const picker =
    options.length <= 4 && !narrow ? (
      <Segmented label="Objetivo" options={options} value={chosen.id} onChange={pick} />
    ) : (
      <div className="strategies__select">
        <label htmlFor={selectId} className="strategies__select-label">
          Objetivo
        </label>
        <select id={selectId} className="text-input" value={chosen.id} onChange={(event) => pick(event.target.value)}>
          {options.map((o) => (
            <option key={o.id} value={o.id}>
              {o.label}
            </option>
          ))}
        </select>
      </div>
    );
  return <ObjectiveBasket key={chosen.id} objective={chosen} picker={picker} />;
}

type ObjectiveProps = { objective: Objective; picker: ReactNode };

/** A cesta de um objetivo: as classes vêm dos caminhos (as do servidor, ou as que a pessoa escolheu). */
function ObjectiveBasket({ objective, picker }: Readonly<ObjectiveProps>) {
  const [shares, setShares] = useState<StrategyClassShare[] | null>(sharesFromAddress);
  const strategies = useStrategies(objective.id, { deadline: null, mix: null, basket: shares });
  const data = strategies.data;
  const entry = data?.strategies.find((e) => e.params.kind === "basket");
  const serverShares = entry?.params.kind === "basket" ? entry.params.classes : null;
  const chosen = shares ?? serverShares;
  const header = (summary?: string) => (
    <>
      <PageHeader
        title={TITLE}
        summary={summary}
        infoLabel="Como a cesta é montada"
        info="Em cada classe, os ativos são medidos pelas suas perguntas ligadas a uma regra automática. A cesta pega os primeiros pela regra (aderência, cobertura, quem já está na carteira, liquidez e ticker), um por emissor e com teto por segmento. Quem está fora da carteira entra só no cenário: antes de qualquer aporte, estude e responda todas as perguntas dele."
        actions={
          <div className="strategies__controls">
            {picker}
            <HowToReadToggle />
          </div>
        }
      />
      <p className="study-label" role="note">
        {STUDY_LABEL}
      </p>
    </>
  );
  if (strategies.isError && !data) {
    return (
      <>
        {header()}
        <GlassCard as="section" className="state-card" role="alert">
          <h2 className="state-card__title">Não consegui montar a cesta deste objetivo</h2>
          <p className="state-card__text">{errorMessage(strategies.error)}</p>
          <MagneticButton onClick={() => void strategies.refetch()}>Tentar de novo</MagneticButton>
        </GlassCard>
      </>
    );
  }
  if (!data || !chosen) {
    return (
      <>
        {header()}
        {data ? (
          <p className="muted">Este objetivo não tem cesta: nenhuma classe dele tem régua (pergunta com regra automática).</p>
        ) : (
          <output aria-label="Montando a cesta" className="strategies__loading">
            <Skeleton height={300} radius={22} />
          </output>
        )}
      </>
    );
  }
  const choose = (next: StrategyClassShare[] | null) => {
    setShares(next);
    rememberAddress(objective.id, next);
  };
  return <Basket objective={objective} data={data} shares={chosen} onShares={choose} header={header} />;
}

type BasketProps = {
  objective: Objective;
  data: StrategiesResponse;
  shares: StrategyClassShare[];
  onShares: (shares: StrategyClassShare[] | null) => void;
  header: (summary?: string) => ReactNode;
};

/** O ativo que a pessoa quer cadastrar, com a classe da cesta de onde veio. */
type Adding = { symbol: string; assetClass: AssetClass };

function Basket({ objective, data, shares, onShares, header }: Readonly<BasketProps>) {
  const toast = useToast();
  const income = data.kind === "monthly_income";
  const settings = useBasketSettings();
  const save = useSaveBasketSettings();
  const [draft, setDraft] = useState<BasketSettings | null>(null);
  const [opened, setOpened] = useState<CriteriaTarget | null>(null);
  const [adding, setAdding] = useState<Adding | null>(null);
  const classes = shares.map((s) => s.asset_class);
  const members = useBasketMembers(classes, objective.id, draft);
  const memberPages = members.flatMap((q) => (q.data ? [q.data] : []));

  // As classes da carteira, na ordem da Carteira (as que têm meta ou valor).
  const balanced = data.strategies.find((e) => e.params.kind === "balanced");
  const portfolioClasses = ASSET_CLASSES.filter((c) => balanced?.classes_once.some((k) => k.asset_class === c));
  const toggle = (assetClass: AssetClass) => {
    const next = classes.includes(assetClass) ? classes.filter((c) => c !== assetClass) : [...classes, assetClass];
    const ordered = (balanced?.classes_once ?? [])
      .filter((k) => next.includes(k.asset_class))
      .map((k) => ({ asset_class: k.asset_class, percent: k.percent_before, target_percent: k.target_percent }));
    onShares(defaultShares(ordered));
  };
  const onSave = (next: BasketSettings) =>
    save.mutate(next, {
      onSuccess: () => {
        setDraft(null);
        toast({ tone: "success", message: "Regra da cesta guardada." });
      },
      onError: (error) => toast({ tone: "error", message: errorMessage(error) }),
    });
  const ready = memberPages.length === classes.length && memberPages.length > 0;
  const pages = new Map<AssetClass, CandidatesPage>(memberPages.map((p) => [p.asset_class, p]));

  return (
    <>
      {header(ready ? rulerSummary(memberPages) : undefined)}
      <Panel
        title="Membros da cesta"
        subtitle="Os primeiros de cada classe pela regra da cesta, em partes iguais dentro da classe."
        actions={
          <a className="link-btn" href={strategiesHref(objective.id, shares)}>
            Ver os caminhos deste objetivo
          </a>
        }
        className="basket-members-panel"
      >
        {ready ? <MembersList pages={memberPages} /> : <Skeleton height={72} />}
      </Panel>
      <Panel title="A regra da cesta" titleAs="h2" className="basket-rule-panel">
        {settings.data ? (
          <BasketRule
            classes={portfolioClasses}
            shares={shares}
            pages={pages}
            onToggle={toggle}
            saved={settings.data}
            draft={draft}
            onDraft={setDraft}
            onSave={onSave}
            saving={save.isPending}
          />
        ) : (
          <Skeleton height={120} />
        )}
        {settings.isError && (
          <p className="form-error" role="alert">
            Não consegui ler a regra da cesta agora. {errorMessage(settings.error)}
          </p>
        )}
      </Panel>
      <Ruler
        objectiveId={objective.id}
        classes={classes}
        members={memberPages}
        income={income}
        draft={draft}
        enabled={settings.data !== undefined}
        onOpen={(row) => setOpened({ symbol: row.symbol, market: row.market, assetClass: row.asset_class })}
      />
      <CriteriaSheet
        target={opened}
        onClose={() => setOpened(null)}
        onAdd={(symbol) => {
          const assetClass = opened?.assetClass;
          setOpened(null);
          if (assetClass) setAdding({ symbol, assetClass });
        }}
      />
      <AddAssetSheet
        open={adding !== null}
        initialClass={adding?.assetClass}
        initialSymbol={adding?.symbol}
        onClose={() => setAdding(null)}
        onCreated={(asset) => {
          setAdding(null);
          // O questionário só existe depois do cadastro: a folha abre na aba Nota.
          navigate(`carteira?ativo=${encodeURIComponent(asset.symbol ?? "")}&aba=nota`);
        }}
      />
    </>
  );
}

/** Os membros por classe, numa linha cada: "Ações Nacionais  DELT3 · FORT3 · ITSA4 (na carteira)". */
function MembersList({ pages }: Readonly<{ pages: CandidatesPage[] }>) {
  return (
    <dl className="basket-members-list">
      {pages.map((page) => (
        <div key={page.asset_class} className="basket-members-list__row">
          <dt>{pathClassName(page.asset_class)}</dt>
          <dd>{membersLine(page.rows) || "nenhum ativo passa nas regras da cesta"}</dd>
        </div>
      ))}
    </dl>
  );
}

type RulerProps = {
  objectiveId: string;
  classes: AssetClass[];
  /** Os membros de cada classe (para "O seu número", que não depende do filtro nem da página). */
  members: CandidatesPage[];
  income: boolean;
  draft: BasketSettings | null;
  enabled: boolean;
  onOpen: (row: Candidate) => void;
};

/** Sem classe para medir não há consulta: a ordem pedida fica parada. */
const IDLE_QUERY: ServerSortQuery = { isSuccess: false, isError: false, isPlaceholderData: false };

/** "A régua inteira": o seletor de classe com contagem, os filtros, a tabela de 50 e a paginação. */
function Ruler({ objectiveId, classes, members, income, draft, enabled, onOpen }: Readonly<RulerProps>) {
  const money = useMoney();
  const titleId = useId();
  const tableTop = useRef<HTMLDivElement>(null);
  const state = useRulerFilter(income);
  // A busca espera a pessoa parar de digitar ANTES de mexer na consulta: a primeira tecla não solta os chips nem conta nada.
  const q = useDebouncedValue(state.filter.q.trim(), SEARCH_DEBOUNCE_MS);
  const settled: RulerFilter = { ...state.filter, q };
  const [remembered, chooseClass] = useViewChoice<AssetClass>("cesta.classe", BASKET_CLASSES, "br_stocks");
  const active = classes.includes(remembered) ? remembered : (classes[0] ?? remembered);
  // A ordem pedida vai já na consulta (seta e "Ordenar por" mudam no clique); a lista de antes fica até a nova chegar.
  // Cada gesto da ordem volta à primeira página (§ 6.1): o pedido vai já com a página 1.
  const requested = useSort(RULER_SORT, { count: 0, server: true, onGesture: () => state.setPage(1) });
  const order = orderParams(RULER_SORT, requested.state) ?? RULE_ORDER;
  const queries = useBasketRuler(classes, objectiveId, effectiveFilter(settled), order, { active, page: state.page }, draft, enabled);
  const index = classes.indexOf(active);
  const query = queries[index];
  const page = query?.data;
  useServerSort(requested, query ?? IDLE_QUERY);
  const sort = withCount(requested, page?.total ?? 0);
  const pick = (assetClass: AssetClass) => {
    chooseClass(assetClass);
    state.clear();
  };
  // A página nova começa no topo da TABELA, não no título da seção: os filtros ficam para trás (P5 da revisão).
  const goTo = (next: number) => {
    state.setPage(next);
    tableTop.current?.scrollIntoView({ block: "start" });
  };
  const options = classes.map((c, i) => {
    const data = queries[i]?.data;
    return {
      id: c,
      label: (
        <span className="ruler-class" style={{ ["--class-color" as string]: `var(--c-${c})` }}>
          <span className="ruler-class__dot" aria-hidden="true" />
          {pathClassName(c)}
          {data && <span className="ruler-class__count">{classCountLabel(data)}</span>}
        </span>
      ),
    };
  });
  const memberPage = members.find((m) => m.asset_class === active);
  const anyOutside = page?.rows.some((r) => !r.in_portfolio) ?? false;
  const secOff = page?.rows.some((r) => r.reading === "sec_disabled") ?? false;
  const usClass = active === "intl_stocks" || active === "us_reits";
  const noStudyList = usClass && page !== undefined && page.total > 0 && !page.rows.some((r) => r.origin.startsWith("us_")) && state.isDefault;
  return (
    <section className="ruler-section" aria-labelledby={titleId} aria-busy={query?.isFetching || undefined}>
      <header className="ruler-section__head">
        <h2 id={titleId} className="ruler-section__title">
          A régua inteira
        </h2>
        {classes.length > 1 && <Segmented className="ruler-classes" label="Classe da régua" options={options} value={active} onChange={pick} />}
        <p className="ruler-section__count">{page ? basketClassTitle(page) : "Medindo a classe"}</p>
      </header>
      {secOff && <p className="criteria-evidence__reading">{SEC_OFF_PANEL}</p>}
      {noStudyList && (
        <p className="criteria-evidence__reading">
          {EMPTY_STUDY_LIST} <a href="#/mercado/seguidos">Mercado › Seguidos</a>.
        </p>
      )}
      <RulerFilterBar page={page} state={state} income={income} sort={sort} />
      <RulerStatusLine page={page} state={state} />
      <RulerReasons page={page} state={state} />
      {anyOutside && (
        <p className="criteria-note" role="note">
          {TABLE_OUTSIDE_NOTICE}
        </p>
      )}
      {query?.isPending && <Skeleton height={320} />}
      {query?.isError && !page && (
        <div className="criteria-section__error" role="alert">
          <p className="form-error">Não consegui montar a régua desta classe agora. {errorMessage(query.error)}</p>
          <button type="button" className="link-btn" onClick={() => void query.refetch()}>
            Tentar de novo
          </button>
        </div>
      )}
      {page && (
        <>
          <div ref={tableTop} className="ruler-table-top">
            <RulerTable page={page} filter={settled} sort={sort} onOpen={onOpen} />
          </div>
          <RulerPager page={page.page} pageSize={RULER_PAGE_SIZE} matched={page.matched} onPage={goTo} />
        </>
      )}
      <HowToRead
        measures="Das suas perguntas ligadas a uma regra automática, quanto o dado público responde a favor, em cada ativo da classe, e quem passa nas regras da cesta. Tocar na régua de traços abre de onde vem cada resposta."
        scale={CRITERIA_HOW.scale}
        yours={memberPage ? (basketYours(memberPage, money) ?? undefined) : undefined}
      />
    </section>
  );
}
