import { useEffect, useId, useState, type ReactNode } from "react";
import { errorMessage } from "../../api/client";
import { useBenchmarkObjectives } from "../../api/benchmarkQueries";
import type { BenchmarkListResponse, BenchmarkObjective } from "../../api/benchmarkTypes";
import { useObjectives } from "../../api/objectivesQueries";
import type { Objective } from "../../api/objectivesTypes";
import { useSaveDeadline, useStrategies } from "../../api/strategyQueries";
import type { StrategiesResponse, StrategyClassShare } from "../../api/strategyTypes";
import { GlassCard } from "../../components/GlassCard";
import { HowToReadToggle } from "../../components/HowToRead";
import { IconAlert, IconArrowRight } from "../../components/icons";
import { Page, PageHeader, Panel } from "../../components/Layout";
import { MagneticButton } from "../../components/MagneticButton";
import { Segmented } from "../../components/Segmented";
import { Skeleton } from "../../components/Skeleton";
import { useToast } from "../../components/toastContext";
import { listedName, objectiveName } from "../../lib/objectives";
import { useMoney } from "../../lib/privacy";
import { jumpTo } from "../../lib/jumpTo";
import { replaceHash } from "../../lib/historyEntry";
import { hashQuery } from "../../lib/route";
import { useMediaQuery } from "../../lib/useMediaQuery";
import { useSort, useStableOrder } from "../../lib/useSort";
import { benchmarkName, INDEX_STUDY_LABEL, mainWindow, orderedBenchmarks, todayIso, windowTitle } from "../objectives/benchmarkStory";
import { DeadlineField } from "../objectives/DeadlineField";
import { askedDeadline, currentMonth } from "../objectives/needStory";
import { BenchmarkPanel } from "./BenchmarkPanel";
import { GoalMultiples } from "./GoalMultiples";
import { MonthsView } from "./MonthsView";
import { pathRowKey, pathsPremise, pathsSortSpec, useColumns } from "./pathColumns";
import { PathsBoard } from "./PathsBoard";
import { PathsTimeChart } from "./PathsTimeChart";
import { SensitivityTable } from "./SensitivityTable";
import { COPY } from "./strategyCopy";
import { noticeText, pageSummary, STUDY_LABEL } from "./strategyStory";
import { YieldSources } from "./YieldSources";
import { basketTodayLine } from "./basketStory";
import { basketPageHref, legacyBasketHref, parseShares, rulerLinkText } from "./rulerStory";
import "./strategy.css";

/** Uma opção do seletor: um objetivo de valor ou renda em andamento, ou um de índice (em andamento ou conquistado: o placar segue mudando). */
type Choice = { id: string; label: string; value: Objective | null; index: BenchmarkObjective | null };

/** O objetivo do endereço (`?objetivo=<id>`, o atalho "Estratégias deste objetivo"), se ainda está no seletor. */
function objectiveFromAddress(choices: readonly Choice[]): string | null {
  const wanted = hashQuery(window.location.hash).get("objetivo");
  return choices.find((o) => o.id === wanted)?.id ?? choices[0]?.id ?? null;
}

/** Guarda o objetivo no endereço, sem entrada nova no histórico: o link copiado abre no mesmo objetivo. */
function rememberObjective(id: string) {
  const [path] = window.location.hash.split("?");
  replaceHash(`${path ?? "#/planejar/estrategias"}?objetivo=${encodeURIComponent(id)}`);
}

/**
 * Planejar › Estratégias (telas-f1 § 2): para um objetivo, quanto cada
 * caminho de aporte pede (capital, prazo, aporte) e o que ele faz com a meta
 * da carteira. Página de estudo: não há botão principal; a única ação é
 * escolher, no quadro, o caminho que vem selecionado no Aportar. A régua
 * inteira da cesta tem página própria (Planejar › Cesta); o endereço antigo
 * dela (`?secao=estrategias-cesta`) leva para lá.
 */
export function StrategiesScreen() {
  const legacy = legacyBasketHref(window.location.hash);
  useEffect(() => {
    if (legacy) window.location.replace(legacy);
  }, [legacy]);
  return legacy ? null : <StrategiesPage />;
}

function StrategiesPage() {
  const objectives = useObjectives();
  const benchmarks = useBenchmarkObjectives();
  const money = useMoney();
  const active = (objectives.data?.objectives ?? []).filter((o) => o.status === "active");
  const indexes = orderedBenchmarks(benchmarks.data?.objectives ?? []);
  const choices: Choice[] = [
    ...active.map((o) => ({ id: o.id, label: listedName(o, active, money), value: o, index: null })),
    ...indexes.map((o) => ({ id: o.id, label: o.status === "achieved" ? `${benchmarkName(o)} (conquistado)` : benchmarkName(o), value: null, index: o })),
  ];
  const [first] = choices;
  // O seletor nasce com o objetivo do endereço: espera as duas listas, senão o
  // link de um objetivo de índice aberto direto (recarga, favorito) cai no
  // primeiro de valor ou renda, que chega antes. A lista de índice com erro não
  // segura a tela.
  const loading = objectives.isPending || benchmarks.isPending;

  return (
    <Page className="strategies">
      {loading && !objectives.isError && (
        <>
          <PageHeader title="Como chegar lá?" />
          <Skeleton height={420} radius={22} />
        </>
      )}
      {objectives.isError && (
        <>
          <PageHeader title="Como chegar lá?" />
          <GlassCard as="section" className="state-card" role="alert">
            <h2 className="state-card__title">Não consegui carregar os objetivos</h2>
            <p className="state-card__text">{errorMessage(objectives.error)}</p>
            <MagneticButton onClick={() => void objectives.refetch()}>Tentar de novo</MagneticButton>
          </GlassCard>
        </>
      )}
      {objectives.data && !benchmarks.isPending && choices.length === 0 && (
        <>
          <PageHeader title="Como chegar lá?" />
          <GlassCard as="section" className="state-card">
            <h2 className="state-card__title">Nenhum objetivo em andamento</h2>
            <p className="state-card__text">{COPY.states.noObjective}</p>
            <MagneticButton onClick={() => (window.location.hash = "#/planejar/objetivos")}>
              Criar um objetivo <IconArrowRight />
            </MagneticButton>
          </GlassCard>
        </>
      )}
      {objectives.data && !benchmarks.isPending && first && <Loaded choices={choices} first={first} benchmarks={benchmarks.data ?? null} />}
    </Page>
  );
}

/** O que muda a conta, por objetivo: o prazo "só para ver" (`null` segue o guardado), o sob medida e as classes da cesta. */
type View = { draft: string | null; mix: StrategyClassShare[] | null; basket: StrategyClassShare[] | null };
const FRESH: View = { draft: null, mix: null, basket: null };

/** As classes da cesta que vêm no endereço (`?cesta=`, escolhidas na página Cesta), para o objetivo do endereço. */
function viewsFromAddress(): Record<string, View> {
  const query = hashQuery(window.location.hash);
  const id = query.get("objetivo");
  const basket = parseShares(query.get("cesta"));
  return id && basket ? { [id]: { ...FRESH, basket } } : {};
}

type LoadedProps = { choices: Choice[]; first: Choice; benchmarks: BenchmarkListResponse | null };

/** O seletor de objetivo e a visão do escolhido: os caminhos (valor e renda) ou a visão 8 (índice). */
function Loaded({ choices, first, benchmarks }: Readonly<LoadedProps>) {
  const narrow = useMediaQuery("(max-width: 640px)");
  const selectId = useId();
  const [chosenId, setChosenId] = useState<string>(() => objectiveFromAddress(choices) ?? first.id);
  const [views, setViews] = useState<Record<string, View>>(viewsFromAddress);
  const chosen = choices.find((c) => c.id === chosenId) ?? first;

  const pick = (id: string) => {
    setChosenId(id);
    rememberObjective(id);
  };

  const picker =
    choices.length <= 4 && !narrow ? (
      <Segmented label="Objetivo" options={choices.map((c) => ({ id: c.id, label: c.label }))} value={chosen.id} onChange={pick} />
    ) : (
      <div className="strategies__select">
        <label htmlFor={selectId} className="strategies__select-label">
          Objetivo
        </label>
        <select id={selectId} className="text-input" value={chosen.id} onChange={(event) => pick(event.target.value)}>
          {choices.map((c) => (
            <option key={c.id} value={c.id}>
              {c.label}
            </option>
          ))}
        </select>
      </div>
    );

  if (chosen.index) {
    return <IndexStrategies objective={chosen.index} picker={picker} benchmarks={benchmarks} />;
  }
  if (!chosen.value) return null;
  const id = chosen.value.id;
  return (
    <ValueStrategies
      objective={chosen.value}
      picker={picker}
      view={views[id] ?? FRESH}
      setView={(next) => setViews((current) => ({ ...current, [id]: { ...(current[id] ?? FRESH), ...next } }))}
    />
  );
}

type IndexProps = { objective: BenchmarkObjective; picker: ReactNode; benchmarks: BenchmarkListResponse | null };

/** A visão 8 de um objetivo de índice: sem prazo (não existe) e sem os caminhos de aporte (não se aplicam). */
function IndexStrategies({ objective, picker, benchmarks }: Readonly<IndexProps>) {
  const main = mainWindow(objective);
  return (
    <>
      <PageHeader
        title="Como chegar lá?"
        summary={main ? windowTitle(objective, main, todayIso()) : undefined}
        infoLabel="Como o placar contra o índice é medido"
        info="A rentabilidade da carteira pela cota (a mesma da tela Desempenho) contra o alvo, em seis janelas; a carteira-sombra em reais; e, para CDI e IPCA, a conta dos próximos 12 meses pelo Focus. Os caminhos de aporte não se aplicam: um aporte não muda o placar, só a fatia em Renda Fixa."
        actions={
          <div className="strategies__controls">
            {picker}
            <HowToReadToggle />
          </div>
        }
      />
      <p className="study-label" role="note">
        {INDEX_STUDY_LABEL}
      </p>
      <BenchmarkPanel key={objective.id} objective={objective} cdi12m={benchmarks?.forward.cdi_12m_percent ?? null} surveyDate={benchmarks?.forward.survey_date ?? null} />
    </>
  );
}

/** Os caminhos de aporte de um objetivo de valor ou renda (telas-f1 § 2). */
type ValueProps = { objective: Objective; picker: ReactNode; view: View; setView: (next: Partial<View>) => void };

function ValueStrategies({ objective, picker, view, setView }: Readonly<ValueProps>) {
  const money = useMoney();
  const toast = useToast();
  const today = currentMonth();
  const saved = objective.target_date;
  const strategies = useStrategies(objective.id, { deadline: askedDeadline(view.draft, saved, today), mix: view.mix, basket: view.basket });
  const saveDeadline = useSaveDeadline();
  const data = strategies.data;
  const name = objectiveName(objective);

  const save = (month: string) =>
    saveDeadline.mutate(
      { objectiveId: objective.id, month },
      {
        onSuccess: () => {
          setView({ draft: null });
          toast({ tone: "success", message: `Prazo guardado: ${name}.` });
        },
        onError: (error) => toast({ tone: "error", message: errorMessage(error) }),
      },
    );

  const deadlineField = (
    <DeadlineField
      saved={data?.saved_deadline ?? saved}
      draft={view.draft}
      onDraft={(month) => setView({ draft: month })}
      onSave={save}
      saving={saveDeadline.isPending}
      today={today}
      objectiveName={name}
    />
  );

  return (
    <>
      <PageHeader
        title="Como chegar lá?"
        summary={data ? pageSummary(data, money) : undefined}
        infoLabel="Como os caminhos são calculados"
        info={COPY.pageInfo}
        actions={
          <div className="strategies__controls">
            {picker}
            {deadlineField}
            <HowToReadToggle />
          </div>
        }
      />
      <p className="study-label" role="note">
        {STUDY_LABEL}
      </p>

      {strategies.isPending && (
        <output aria-label="Calculando os caminhos" className="strategies__loading">
          <Skeleton height={360} radius={22} />
          <Skeleton height={300} radius={22} />
        </output>
      )}
      {strategies.isError && !data && (
        <GlassCard as="section" className="state-card" role="alert">
          <h2 className="state-card__title">{COPY.states.error}</h2>
          <p className="state-card__text">{errorMessage(strategies.error)}</p>
          <MagneticButton onClick={() => void strategies.refetch()}>Tentar de novo</MagneticButton>
        </GlassCard>
      )}
      {data && (
        <Views data={data} mix={view.mix} onMix={(mix) => setView({ mix })} name={name} refreshing={strategies.isFetching} />
      )}
    </>
  );
}

/** Os avisos de ativo que a tabela "De onde vem o rendimento" explica, com o link para ela. */
const LINKED_NOTICES = new Set(["stopped", "never_paid", "insufficient_history"]);
/** A seção "De onde vem o rendimento": a âncora é um botão (o hash é a rota da tela). */
const YIELD_ANCHOR = "estrategias-rendimento";

type ViewsProps = {
  data: StrategiesResponse;
  mix: StrategyClassShare[] | null;
  onMix: (mix: StrategyClassShare[] | null) => void;
  name: string;
  refreshing: boolean;
};

function Views({ data, mix, onMix, name, refreshing }: Readonly<ViewsProps>) {
  const money = useMoney();
  const income = data.kind === "monthly_income";
  // Uma ordem para os caminhos: o quadro, a faixa de Valor e Tempo, os pequenos múltiplos e o Mês a mês a seguem.
  const pathsSpec = pathsSortSpec(data, useColumns(data));
  const sort = useSort(pathsSpec, { count: data.strategies.length });
  // Trocar o prazo, a cesta ou o sob medida refaz a conta (o quadro fica montado): a chave leva a premissa, e a ordem acompanha.
  const premise = pathsPremise(data);
  const strategies = useStableOrder(data.strategies, (entry) => pathRowKey(premise, entry), pathsSpec, sort.state);
  const ordered: StrategiesResponse = { ...data, strategies };
  return (
    <div className="strategies__views" aria-busy={refreshing || undefined}>
      {data.notices.length > 0 && (
        <ul className="strategy-notices" aria-label="Avisos das premissas">
          {data.notices.map((notice) => (
            <li key={notice.code} className="strategy-notice">
              <IconAlert width={16} height={16} aria-hidden="true" />
              <span>
                {noticeText(notice, data, money)}
                {LINKED_NOTICES.has(notice.code) && (
                  <>
                    {" "}
                    Veja{" "}
                    <button type="button" className="link-btn" onClick={() => jumpTo(YIELD_ANCHOR)}>
                      De onde vem o rendimento
                    </button>
                    , abaixo.
                  </>
                )}
              </span>
            </li>
          ))}
        </ul>
      )}
      {!data.deadline && <p className="strategies__no-deadline">{COPY.states.noDeadline}</p>}
      {data.deadline_passed && data.deadline && <p className="strategies__no-deadline">{COPY.states.deadlinePassed(data.deadline)}</p>}
      <PathsBoard key={data.objective_id} data={ordered} sort={sort} mix={mix} onMix={onMix} objectiveName={name} />
      <GoalMultiples data={ordered} />
      <div id={YIELD_ANCHOR} tabIndex={-1}>
        <YieldSources data={data} />
      </div>
      {income && (
        <div className="strategies__pair">
          <MonthsView data={ordered} />
          <PathsTimeChart data={data} />
        </div>
      )}
      <SensitivityTable data={data} />
      <BasketToday data={data} />
    </div>
  );
}

/**
 * A cesta de hoje: os membros por classe e o link com contagem para a régua
 * inteira, na página Cesta (com o objetivo e as classes no endereço). A régua
 * saiu daqui (decisão do coordenador, 2026-12-09).
 */
function BasketToday({ data }: Readonly<{ data: StrategiesResponse }>) {
  const entry = data.strategies.find((e) => e.params.kind === "basket");
  if (entry?.params.kind !== "basket" || !entry.basket || entry.basket.length === 0) return null;
  const total = entry.basket.reduce((sum, b) => sum + b.total, 0);
  return (
    <Panel title="A cesta pelos seus critérios" titleAs="h2" className="basket-today">
      <p className="basket-today__line">{basketTodayLine(entry.basket)}</p>
      <a className="basket-today__link" href={basketPageHref(data.objective_id, entry.params.classes)}>
        {rulerLinkText(total, entry.basket.length)} <IconArrowRight aria-hidden="true" />
      </a>
    </Panel>
  );
}
