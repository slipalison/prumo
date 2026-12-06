import { useId, useState } from "react";
import { errorMessage } from "../../api/client";
import { useObjectives } from "../../api/objectivesQueries";
import type { Objective } from "../../api/objectivesTypes";
import { useSaveDeadline, useStrategies } from "../../api/strategyQueries";
import type { StrategiesResponse, StrategyClassShare } from "../../api/strategyTypes";
import { GlassCard } from "../../components/GlassCard";
import { HowToReadToggle } from "../../components/HowToRead";
import { IconAlert, IconArrowRight } from "../../components/icons";
import { Page, PageHeader } from "../../components/Layout";
import { MagneticButton } from "../../components/MagneticButton";
import { Segmented } from "../../components/Segmented";
import { Skeleton } from "../../components/Skeleton";
import { useToast } from "../../components/toastContext";
import { listedName, objectiveName } from "../../lib/objectives";
import { useMoney } from "../../lib/privacy";
import { jumpTo } from "../../lib/jumpTo";
import { hashQuery } from "../../lib/route";
import { useMediaQuery } from "../../lib/useMediaQuery";
import { DeadlineField } from "../objectives/DeadlineField";
import { askedDeadline, currentMonth } from "../objectives/needStory";
import { GoalMultiples } from "./GoalMultiples";
import { MonthsView } from "./MonthsView";
import { PathsBoard } from "./PathsBoard";
import { PathsTimeChart } from "./PathsTimeChart";
import { SensitivityTable } from "./SensitivityTable";
import { COPY } from "./strategyCopy";
import { noticeText, pageSummary, STUDY_LABEL } from "./strategyStory";
import { YieldSources } from "./YieldSources";
import { BasketView } from "./BasketView";
import "./strategy.css";

/** O objetivo do endereço (`?objetivo=<id>`, o atalho "Estratégias deste objetivo"), se ainda está em andamento. */
function objectiveFromAddress(active: readonly Objective[]): string | null {
  const wanted = hashQuery(window.location.hash).get("objetivo");
  return active.find((o) => o.id === wanted)?.id ?? active[0]?.id ?? null;
}

/** Guarda o objetivo no endereço, sem entrada nova no histórico: o link copiado abre no mesmo objetivo. */
function rememberObjective(id: string) {
  const [path] = window.location.hash.split("?");
  window.history.replaceState(null, "", `${path ?? "#/planejar/estrategias"}?objetivo=${encodeURIComponent(id)}`);
}

/**
 * Planejar › Estratégias (telas-f1 § 2): para um objetivo, quanto cada
 * caminho de aporte pede (capital, prazo, aporte) e o que ele faz com a meta
 * da carteira. Página de estudo: não há botão principal; a única ação é
 * escolher, no quadro, o caminho que vem selecionado no Aportar.
 */
export function StrategiesScreen() {
  const objectives = useObjectives();
  const active = (objectives.data?.objectives ?? []).filter((o) => o.status === "active");
  const [first] = active;

  return (
    <Page className="strategies">
      {objectives.isPending && (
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
      {objectives.data && active.length === 0 && (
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
      {objectives.data && first && <Loaded active={active} first={first} />}
    </Page>
  );
}

/** O que muda a conta, por objetivo: o prazo "só para ver" (`null` segue o guardado) e o sob medida. */
type View = { draft: string | null; mix: StrategyClassShare[] | null; basket: StrategyClassShare[] | null };
const FRESH: View = { draft: null, mix: null, basket: null };

function Loaded({ active, first }: Readonly<{ active: Objective[]; first: Objective }>) {
  const money = useMoney();
  const toast = useToast();
  const narrow = useMediaQuery("(max-width: 640px)");
  const selectId = useId();
  const [objectiveId, setObjectiveId] = useState<string>(() => objectiveFromAddress(active) ?? first.id);
  const [views, setViews] = useState<Record<string, View>>({});
  const objective = active.find((o) => o.id === objectiveId) ?? first;
  const view = views[objective.id] ?? FRESH;
  const setView = (next: Partial<View>) => setViews((current) => ({ ...current, [objective.id]: { ...(current[objective.id] ?? FRESH), ...next } }));
  const today = currentMonth();
  const saved = objective.target_date;
  const strategies = useStrategies(objective.id, { deadline: askedDeadline(view.draft, saved, today), mix: view.mix, basket: view.basket });
  const saveDeadline = useSaveDeadline();
  const data = strategies.data;
  const name = objectiveName(objective);

  const pick = (id: string) => {
    setObjectiveId(id);
    rememberObjective(id);
  };

  const picker =
    active.length <= 4 && !narrow ? (
      <Segmented label="Objetivo" options={active.map((o) => ({ id: o.id, label: listedName(o, active, money) }))} value={objective.id} onChange={pick} />
    ) : (
      <div className="strategies__select">
        <label htmlFor={selectId} className="strategies__select-label">
          Objetivo
        </label>
        <select id={selectId} className="text-input" value={objective.id} onChange={(event) => pick(event.target.value)}>
          {active.map((o) => (
            <option key={o.id} value={o.id}>
              {listedName(o, active, money)}
            </option>
          ))}
        </select>
      </div>
    );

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
        <Views
          data={data}
          mix={view.mix}
          onMix={(mix) => setView({ mix })}
          basket={view.basket}
          onBasket={(basket) => setView({ basket })}
          name={name}
          refreshing={strategies.isFetching}
        />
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
  basket: StrategyClassShare[] | null;
  onBasket: (basket: StrategyClassShare[] | null) => void;
  name: string;
  refreshing: boolean;
};

function Views({ data, mix, onMix, basket, onBasket, name, refreshing }: Readonly<ViewsProps>) {
  const money = useMoney();
  const income = data.kind === "monthly_income";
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
      <PathsBoard key={data.objective_id} data={data} mix={mix} onMix={onMix} objectiveName={name} />
      <GoalMultiples data={data} />
      <div id={YIELD_ANCHOR} tabIndex={-1}>
        <YieldSources data={data} />
      </div>
      {income && (
        <div className="strategies__pair">
          <MonthsView data={data} />
          <PathsTimeChart data={data} />
        </div>
      )}
      <SensitivityTable data={data} />
      <BasketView key={`cesta-${data.objective_id}`} data={data} shares={basket} onShares={onBasket} />
    </div>
  );
}
