import { useQueryClient } from "@tanstack/react-query";
import { AnimatePresence, motion } from "motion/react";
import { useEffect, useId, useState, type SubmitEvent } from "react";
import { errorMessage } from "../../api/client";
import { cashKeys } from "../../api/cashQueries";
import { incomeKeys } from "../../api/incomeQueries";
import { objectivesKeys, useObjectives } from "../../api/objectivesQueries";
import { useLastContribution } from "../../api/contributions";
import { usePlan } from "../../api/queries";
import { strategyKeys } from "../../api/strategy";
import { useStrategies } from "../../api/strategyQueries";
import { paramsOf, type StrategyClassShare, type StrategyParams } from "../../api/strategyTypes";
import type { Objective } from "../../api/objectivesTypes";
import type { Asset, AssetClass, Plan, Portfolio } from "../../api/types";
import type { ShareClass } from "../strategy/ClassShareChips";
import { GlassCard } from "../../components/GlassCard";
import { IconArrowRight, IconSparkle } from "../../components/icons";
import { Grid, Page } from "../../components/Layout";
import { MagneticButton } from "../../components/MagneticButton";
import { MoneyInput } from "../../components/MoneyInput";
import { Plumb, type PlumbState } from "../../components/Plumb";
import { useToast } from "../../components/toastContext";
import { cx } from "../../lib/cx";
import { formatBRL } from "../../lib/format";
import { DURATION } from "../../lib/motion";
import { sumTargets, targetsFromClasses } from "../../lib/goals";
import { useMoney } from "../../lib/privacy";
import { needsRating, ratingIntro } from "../../lib/rating";
import { CashSuggestion } from "../cash/CashSuggestion";
import { PlanObjectives } from "../objectives/PlanObjectives";
import { SamePaths } from "./SamePaths";
import { Onboarding } from "../onboarding/Onboarding";
import { AddAssetSheet } from "../portfolio/AddAssetSheet";
import type { StudyMember } from "../../api/basketTypes";
import { BASKET_CLASSES, STUDY_RATE_INTRO } from "../strategy/basketStory";
import { RateAssetSheet, type RatingTarget } from "../portfolio/RateAssetSheet";
import { BalancePanel, type BalanceClass } from "./BalancePanel";
import { ContributionSheet } from "./ContributionSheet";
import { suggested, type Marks } from "./marks";
import { PlanResult } from "./PlanResult";
import { headlineOf } from "./headline";
import { aportarHref, choiceFromAddress, choiceOf, pathProblemOf, type PathChoice } from "./pathChoice";
import { hashQuery } from "../../lib/route";
import { StrategyPicker } from "./StrategyPicker";
import { notPayingClasses, planStrategyLine, registeredLine, sameParams } from "../strategy/strategyStory";
import { COPY } from "../strategy/strategyCopy";
import { contributionsLink } from "../contributions/contributionsAddress";

const QUICK_AMOUNTS = [500, 1000, 2000, 5000];

/** O último objetivo escolhido no Aportar, lembrado neste navegador (o padrão do próximo aporte). */
const LAST_OBJECTIVE_KEY = "prumo.aportar.objetivo";

function readLastObjective(): string | null {
  try {
    return window.localStorage.getItem(LAST_OBJECTIVE_KEY);
  } catch {
    return null;
  }
}

/**
 * O endereço acompanha o caminho na tela, sem entrada nova no histórico: o
 * link copiado (ou a recarga) abre no mesmo objetivo e no mesmo caminho.
 */
function rememberInAddress(choice: PathChoice): void {
  window.history.replaceState(null, "", aportarHref(choice));
}

function saveLastObjective(id: string | null): void {
  try {
    if (id) window.localStorage.setItem(LAST_OBJECTIVE_KEY, id);
    else window.localStorage.removeItem(LAST_OBJECTIVE_KEY);
  } catch {
    // Armazenamento bloqueado: a escolha vale até recarregar.
  }
}


/**
 * O caminho de partida, quando a lista de objetivos chega: o do endereço (o
 * link de Estratégias), senão o último objetivo deste navegador com o caminho
 * guardado dele; `null` para seguir o padrão.
 */
function startingChoice(objectives: readonly Objective[], measured: readonly ShareClass[], current: StrategyParams): PathChoice | null {
  const asked = choiceFromAddress(hashQuery(window.location.hash), objectives, measured);
  if (asked) return asked;
  const last = objectives.find((o) => o.id === readLastObjective());
  return last ? { objectiveId: last.id, params: paramsOf(last.strategy) ?? current } : null;
}

/** `R$ 500`, `R$ 1.000`: os atalhos fixos não são dado da pessoa, e aparecem sempre. */
const formatQuick = (value: number) => formatBRL(value).replace(",00", "");

type ContributeScreenProps = { portfolio: Portfolio };

/** O texto do botão do valor: calculando, refazer a conta do plano na tela, ou calcular. */
function submitLabel(pending: boolean, planned: boolean): string {
  if (pending) return "Equilibrando…";
  return planned ? "Recalcular" : "Calcular";
}

/** O prumo do campo: balança enquanto calcula, comemora o registro e assenta com o plano. */
function plumbStateOf(pending: boolean, registered: boolean, planned: boolean): PlumbState {
  if (pending) return "swinging";
  if (registered) return "success";
  return planned ? "settled" : "idle";
}

export function ContributeScreen({ portfolio }: Readonly<ContributeScreenProps>) {
  const [onboarding, setOnboarding] = useState(false);
  const [rating, setRating] = useState<RatingTarget>(null);

  // O assistente fica fora do ramo: quando o primeiro ativo entra, a tela vira
  // a calculadora, e o assistente precisa continuar aberto para o passo final.
  return (
    <>
      {portfolio.assets.length === 0 ? (
        <Page className="contribute">
          <GlassCard as="section" className="welcome" aria-labelledby="welcome-title">
            <Plumb state="idle" size={110} label="Prumo esperando a carteira" />
            <h1 id="welcome-title" className="welcome__title">
              Vamos colocar sua carteira no prumo
            </h1>
            <p className="welcome__text">
              Em três passos: seu perfil, o primeiro ativo, e pronto — a partir daí você só diz quanto vai aportar.
            </p>
            <MagneticButton onClick={() => setOnboarding(true)} className="wide">
              <IconSparkle /> Montar minha carteira
            </MagneticButton>
          </GlassCard>
        </Page>
      ) : (
        <Calculator portfolio={portfolio} />
      )}
      <Onboarding
        open={onboarding}
        portfolio={portfolio}
        onClose={() => setOnboarding(false)}
        onRateAsset={(asset) => {
          setOnboarding(false);
          setRating({ asset, intro: ratingIntro(asset) });
        }}
      />
      <RateAssetSheet target={rating} portfolio={portfolio} onClose={() => setRating(null)} />
    </>
  );
}

/** Os valores rápidos, com o último aporte no fim quando ele não é um deles. */
function quickAmounts(lastAmount: number | undefined): readonly number[] {
  return lastAmount && !QUICK_AMOUNTS.includes(lastAmount) ? [...QUICK_AMOUNTS, lastAmount] : QUICK_AMOUNTS;
}

/** Por que "Calcular" está desligado: sem valor, ou o caminho incompleto. */
function describedBy(amount: number, pathProblem: string | null, ids: { zero: string; path: string }): string | undefined {
  if (amount <= 0) return ids.zero;
  return pathProblem === null ? undefined : ids.path;
}

/** O direcionado de mais de uma classe vai como sob medida no "O mesmo valor em cada caminho". */
function customMix(params: StrategyParams, pathProblem: string | null): StrategyClassShare[] | null {
  return params.kind === "directed" && params.classes.length > 1 && pathProblem === null ? params.classes : null;
}

/** As classes da cesta escolhidas no seletor, para a linha da cesta nos caminhos. */
function basketMix(params: StrategyParams, pathProblem: string | null): StrategyClassShare[] | null {
  return params.kind === "basket" && pathProblem === null ? params.classes : null;
}

function Calculator({ portfolio }: Readonly<{ portfolio: Portfolio }>) {
  const titleId = useId();
  const inputId = useId();
  const zeroHintId = useId();
  const [amount, setAmount] = useState(0);
  // Quanto do valor digitado é caixa (o que o aporte registrado vai baixar).
  const [cashIncluded, setCashIncluded] = useState(0);
  const [plan, setPlan] = useState<Plan | null>(null);
  // O que a pessoa marcou como comprado no plano na tela, por ativo. Plano novo
  // (ou nenhum) começa sem marca: marca de um plano não vale para outro.
  const [marks, setMarks] = useState<Marks>({});
  const [confirming, setConfirming] = useState(false);
  const [registered, setRegistered] = useState(false);
  const [rating, setRating] = useState<RatingTarget>(null);
  // O cadastro: a classe e, vindo de "Para estudar", o ticker do membro da cesta.
  const [adding, setAdding] = useState<{ assetClass: AssetClass; symbol?: string } | null>(null);
  const planMutation = usePlan();
  const last = useLastContribution();
  const objectivesQuery = useObjectives();
  const activeObjectives = (objectivesQuery.data?.objectives ?? []).filter((o) => o.status === "active");
  const pathProblemId = useId();
  const [chosenPath, setChosenPath] = useState<PathChoice>({ params: { kind: "balanced" }, objectiveId: null });
  // Sem metas por classe, "Pela meta da carteira" fica desligado e a tela
  // mostra o direcionado; quando as metas chegam (o assistente do primeiro
  // uso), o balanceado volta sozinho.
  const goalsMissing = sumTargets(targetsFromClasses(portfolio.classes)) === 0;
  const path: PathChoice =
    goalsMissing && chosenPath.params.kind === "balanced" ? { ...chosenPath, params: { kind: "directed", classes: [] } } : chosenPath;
  // O último objetivo escolhido vira o padrão quando a lista chega (uma vez só).
  const [seeded, setSeeded] = useState(false);
  // O plano limpou marcas de "Comprei" ao trocar o caminho: a frase avisa.
  const [cleared, setCleared] = useState(false);
  // O valor do plano que saiu da tela porque o caminho ficou incompleto (o
  // direcionado sem classe): quando o caminho fecha de novo, a conta volta sozinha.
  const [awaiting, setAwaiting] = useState<number | null>(null);
  const toast = useToast();
  const money = useMoney();
  const queryClient = useQueryClient();

  const lastAmount = last.data?.value;
  const quick = quickAmounts(lastAmount);
  const noGoals = goalsMissing;

  const replacePlan = (next: Plan | null) => {
    setPlan(next);
    setMarks({});
  };

  const objectiveOf = (id: string | null) => activeObjectives.find((o) => o.id === id) ?? null;
  const pathProblem = pathProblemOf(path);
  // Valor e Tempo do caminho na tela: o quadro de Estratégias do objetivo, com
  // o sob medida e as classes da cesta do seletor (sem eles, o quadro não teria
  // a linha deste caminho).
  const strategies = useStrategies(path.objectiveId, {
    deadline: null,
    mix: customMix(path.params, pathProblem),
    basket: basketMix(path.params, pathProblem),
  });

  const calculate = (value: number = amount, choice: PathChoice = path) => {
    if (value <= 0 || planMutation.isPending || pathProblemOf(choice) !== null) return;
    setRegistered(false);
    planMutation.mutate(
      { amount: value, strategy: choiceOf(choice) },
      {
        onSuccess: replacePlan,
        onError: (error) => toast({ tone: "error", message: errorMessage(error) }),
      },
    );
  };

  /**
   * Trocar o caminho, as classes ou o objetivo: com o plano na tela, a conta é
   * refeita na hora e as marcas de "Comprei" saem (valem para o plano em que
   * foram feitas). Objetivo com caminho guardado traz o caminho junto.
   */
  const changePath = (next: PathChoice) => {
    let chosen = next;
    if (next.objectiveId !== path.objectiveId) {
      saveLastObjective(next.objectiveId);
      const saved = paramsOf(objectiveOf(next.objectiveId)?.strategy);
      if (saved) chosen = { ...next, params: saved };
    }
    setChosenPath(chosen);
    rememberInAddress(chosen);
    const amountOnScreen = plan?.amount ?? awaiting;
    if (amountOnScreen === null) return;
    if (plan) setCleared(Object.keys(marks).length > 0);
    if (pathProblemOf(chosen) === null) {
      setAwaiting(null);
      calculate(amountOnScreen, chosen);
    } else {
      setAwaiting(amountOnScreen);
      replacePlan(null);
    }
  };

  const shareClasses = portfolio.classes
    .filter((c) => c.target_percent > 0 || c.current_percent > 0)
    .map((c) => ({ asset_class: c.asset_class, percent: c.current_percent, target_percent: c.target_percent }));
  // Quando a lista chega (uma vez só): o objetivo e o caminho do endereço
  // (o link de Estratégias); sem eles, o último objetivo deste navegador.
  if (!seeded && objectivesQuery.data) {
    setSeeded(true);
    const measured = shareClasses.filter((c) => BASKET_CLASSES.includes(c.asset_class));
    const start = startingChoice(activeObjectives, measured, chosenPath.params);
    if (start) {
      setChosenPath(start);
      saveLastObjective(start.objectiveId);
    }
  }
  const fromStrategies = (() => {
    const saved = paramsOf(objectiveOf(path.objectiveId)?.strategy);
    return saved !== null && sameParams(saved, path.params);
  })();

  // O valor muda por digitação, chip ou caixa incluído: o plano na tela deixa
  // de valer em qualquer um dos três. Valor menor que o caixa incluído desfaz
  // a inclusão: o caixa nunca passa do aporte.
  const changeAmount = (value: number, included: number = cashIncluded) => {
    setAmount(value);
    setCashIncluded(value >= included ? included : 0);
    setCleared(false);
    setAwaiting(null);
    if (plan) replacePlan(null);
  };

  const submit = (event: SubmitEvent) => {
    event.preventDefault();
    calculate();
  };

  // Registrado o aporte, o "Já comprei" que abriu a folha está saindo de cena
  // (ainda no DOM, animando): a folha devolveria o foco a um botão que some em
  // seguida. Quem recebe o foco é o campo de valor — o próximo aporte começa ali.
  useEffect(() => {
    if (registered) document.getElementById(inputId)?.focus({ preventScroll: true });
  }, [registered, inputId]);

  const plumbState = plumbStateOf(planMutation.isPending, registered, plan !== null);
  // A carteira de hoje, para o espaço ao lado do campo antes do primeiro cálculo
  // (o mesmo painel que depois mostra antes e depois do aporte).
  const today: BalanceClass[] = portfolio.classes.map((c) => ({
    asset_class: c.asset_class,
    target_percent: c.target_percent,
    percent_before: c.current_percent,
    percent_after: c.current_percent,
    allocated: 0,
  }));
  const hasToday = today.some((c) => c.target_percent > 0 || c.percent_before > 0);
  // O campo fica na coluna da esquerda e a carteira (hoje, ou antes e depois) ao
  // lado dele, desde antes do cálculo: o campo não muda de lugar nem de tamanho
  // quando o plano chega. Sem carteira para mostrar, o campo fica centrado.
  const sideBySide = plan !== null || registered || hasToday;
  const assetActions = {
    onRateAsset: (asset: Asset) => setRating({ asset, intro: ratingIntro(asset) }),
    onEditAsset: (asset: Asset) => setRating({ asset }),
    onAddAsset: (assetClass: AssetClass) => setAdding({ assetClass }),
    onAddStudy: (member: StudyMember) => setAdding({ assetClass: member.asset_class, symbol: member.symbol }),
  };

  return (
    <Page className="contribute">
      <Grid cols="aside-main" className={cx("contribute__layout", sideBySide ? "has-result" : "is-solo")}>
        <GlassCard as="section" className="ask" aria-labelledby={titleId}>
          <form className="ask__form" onSubmit={submit}>
            <div className="ask__head">
              <Plumb
                state={plumbState}
                size={sideBySide ? 34 : 58}
                label={planMutation.isPending ? "Equilibrando a carteira" : "Prumo"}
              />
              <h1 id={titleId} className="ask__title">
                Quanto você vai aportar?
              </h1>
            </div>
            <MoneyInput
              id={inputId}
              labelledBy={titleId}
              size="hero"
              value={amount}
              onChange={changeAmount}
              focusOnMount
              screenFocus
              onEnter={() => calculate()}
            />
            {/* Sem valor, o botão fica desligado: a frase diz por quê, em vez de um botão que parece quebrado. */}
            {amount <= 0 && (
              <p id={zeroHintId} className="ask__zero-hint">
                Digite quanto vai aportar para ver o que comprar.
              </p>
            )}
            <CashSuggestion amount={amount} included={cashIncluded} onChange={changeAmount} />
            <fieldset className="quick" aria-label="Valores rápidos">
              {quick.map((value) => (
                <motion.button
                  key={value}
                  type="button"
                  className={cx("chip chip--quick", value === amount && "is-active")}
                  whileTap={{ scale: 0.94 }}
                  onClick={() => {
                    setAmount(value);
                    setCashIncluded((current) => (value >= current ? current : 0));
                    calculate(value);
                  }}
                >
                  {value === lastAmount ? `Último: ${money.brl(value)}` : formatQuick(value)}
                </motion.button>
              ))}
            </fieldset>
            <StrategyPicker
              value={path}
              onChange={changePath}
              classes={shareClasses}
              noTargets={noGoals}
              objectives={activeObjectives}
              fromStrategies={fromStrategies}
              problemId={pathProblemId}
              headline={headlineOf(strategies.data?.strategies, path.params)}
              notPaying={notPayingClasses(strategies.data?.strategies)}
            />
            {cleared && plan && (
              <output className="path-picker__cleared">{COPY.picker.marksCleared}</output>
            )}
            {/* Com o plano na tela, a ação principal é registrar o que foi
                comprado: refazer a conta vira secundário ("Recalcular"). Mudar
                o valor descarta o plano, e "Calcular" volta a ser o primário. */}
            <MagneticButton
              type="submit"
              variant={plan ? "ghost" : "primary"}
              disabled={amount <= 0 || pathProblem !== null}
              aria-describedby={describedBy(amount, pathProblem, { zero: zeroHintId, path: pathProblemId })}
              loading={planMutation.isPending}
              className="ask__submit"
            >
              {submitLabel(planMutation.isPending, plan !== null)}
              {!planMutation.isPending && !plan && <IconArrowRight />}
            </MagneticButton>
          </form>
          {noGoals && (
            <p className="ask__hint">
              Você ainda não tem metas. <a href="#/ajustes/metas">Defina em Metas</a> para eu saber para onde levar a carteira.
            </p>
          )}
        </GlassCard>

        <AnimatePresence mode="wait">
          {registered && (
            <motion.output
              key="registered"
              className="registered glass"
              initial={{ opacity: 0, scale: 0.96 }}
              animate={{ opacity: 1, scale: 1 }}
              exit={{ opacity: 0 }}
              transition={{ duration: DURATION.base }}
            >
              <Plumb state="success" size={72} label="Aporte registrado" />
              <div>
                <h2 className="registered__title">Aporte registrado!</h2>
                <p className="field__hint">A carteira já está atualizada. Até o próximo.</p>
                {/* O registro entra em Carteira › Aportes com a origem Aportar. */}
                <a className="link-btn registered__link" href={contributionsLink.aportar()}>
                  Ver em Aportes
                </a>
              </div>
            </motion.output>
          )}
          {plan && !registered && (
            <PlanResult
              key="plan"
              plan={plan}
              assets={portfolio.assets}
              marks={marks}
              onMark={(item, mark) => setMarks((current) => ({ ...current, [item.asset_id]: mark }))}
              onUnmark={(item) => setMarks((current) => Object.fromEntries(Object.entries(current).filter(([id]) => id !== item.asset_id)))}
              onMarkAll={() =>
                setMarks((current) => Object.fromEntries(plan.items.map((item) => [item.asset_id, current[item.asset_id] ?? suggested(item)])))
              }
              onConfirm={() => setConfirming(true)}
              strategyLine={plan.strategy || path.objectiveId ? planStrategyLine(path.params, objectiveOf(path.objectiveId)) : undefined}
              comparison={
                <SamePaths
                  amount={plan.amount}
                  mix={customMix(path.params, pathProblem)}
                  basket={basketMix(path.params, pathProblem)}
                  objectiveId={path.objectiveId}
                  current={path.params}
                  onPick={(params) => changePath({ ...path, params })}
                  objective={objectiveOf(path.objectiveId)}
                  board={strategies.data}
                />
              }
              {...assetActions}
            >
              <PlanObjectives plan={plan} />
            </PlanResult>
          )}
        </AnimatePresence>
        {!plan && !registered && hasToday && (
          <BalancePanel classes={today} totalBefore={portfolio.total_value} totalAfter={portfolio.total_value} mode="today" />
        )}
      </Grid>

      <RateAssetSheet
        target={rating}
        portfolio={portfolio}
        onClose={() => setRating(null)}
        // Com nota nova, o plano na tela ficou velho: refaz com o mesmo valor.
        onSaved={() => {
          if (plan) calculate(plan.amount);
        }}
      />

      {/* O aviso "classe sem ativo" cadastra aqui mesmo: quem nasce sem nota
          segue para o checklist; quem já tem nota refaz o plano na hora. */}
      <AddAssetSheet
        open={adding !== null}
        initialClass={adding?.assetClass}
        initialSymbol={adding?.symbol}
        onClose={() => setAdding(null)}
        onCreated={(asset) => {
          // De "Para estudar", o cadastro termina na nota (o questionário só existe depois dele).
          const fromStudy = adding?.symbol !== undefined;
          setAdding(null);
          if (needsRating(asset)) setRating({ asset, intro: fromStudy ? STUDY_RATE_INTRO : ratingIntro(asset) });
          else if (plan) calculate(plan.amount);
        }}
      />

      {plan && (
        <ContributionSheet
          open={confirming}
          plan={plan}
          marks={marks}
          cashIncluded={cashIncluded}
          strategy={choiceOf(path)}
          strategyLine={registeredLine(path.params, objectiveOf(path.objectiveId))}
          onClose={() => setConfirming(false)}
          onRegistered={() => {
            setConfirming(false);
            setRegistered(true);
            replacePlan(null);
            setAmount(0);
            setCashIncluded(0);
            // O aporte baixou o caixa que usou: o saldo e a renda se refazem.
            void queryClient.invalidateQueries({ queryKey: cashKeys.all });
            void queryClient.invalidateQueries({ queryKey: incomeKeys.all });
            // O aporte entra na média e no valor dos objetivos, e na conta dos caminhos.
            void queryClient.invalidateQueries({ queryKey: objectivesKeys.all });
            void queryClient.invalidateQueries({ queryKey: strategyKeys.all });
            setCleared(false);
            toast({ tone: "success", message: "Aporte registrado. A carteira já está atualizada." });
          }}
        />
      )}
    </Page>
  );
}
