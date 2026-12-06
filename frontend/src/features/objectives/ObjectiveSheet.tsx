import { useEffect, useId, useState, type SubmitEvent } from "react";
import { errorMessage } from "../../api/client";
import { useCreateObjective, useUpdateObjective } from "../../api/objectivesQueries";
import type {
  CreateObjectiveRequest,
  IncomeMode,
  Objective,
  ObjectiveKind,
  ObjectivesDefaults,
  UpdateObjectiveRequest,
} from "../../api/objectivesTypes";
import type { AssetClass } from "../../api/types";
import { ASSET_CLASSES } from "../../api/types";
import { MagneticButton } from "../../components/MagneticButton";
import { MoneyInput } from "../../components/MoneyInput";
import { Sheet } from "../../components/Sheet";
import { useToast } from "../../components/toastContext";
import { CLASS_META } from "../../lib/assetClasses";
import { formatPercent, parseDecimal } from "../../lib/format";
import { formatPoints, inflationSourceText, objectiveName, percentToField, returnDefaultText } from "../../lib/objectives";
import { useMoney } from "../../lib/privacy";
import { BenchmarkForm } from "./BenchmarkForm";
import { BENCHMARK_SHEET_DESCRIPTION } from "./benchmarkStory";
import { currentMonth, deadlineError } from "./needStory";

/** As taxas que a folha aceita, em % ao ano (os mesmos limites do servidor). */
type RateKey = "real_return" | "inflation" | "income_growth" | "income_yield" | "scenario_spread";

const RATES: Record<RateKey, { label: string; min: number; max: number }> = {
  real_return: { label: "Rentabilidade acima da inflação (% ao ano)", min: -50, max: 50 },
  inflation: { label: "Inflação (% ao ano)", min: -10, max: 50 },
  income_growth: { label: "Crescimento dos proventos acima da inflação (% ao ano)", min: -50, max: 50 },
  income_yield: { label: "Rendimento do dinheiro novo (% ao ano)", min: 0, max: 50 },
  scenario_spread: { label: "Amplitude dos cenários (pontos ao ano)", min: 0, max: 20 },
};

type RateFields = Record<RateKey, string>;

const EMPTY_RATES: RateFields = { real_return: "", inflation: "", income_growth: "", income_yield: "", scenario_spread: "" };

/** Texto do campo → número, `null` (vazio = padrão) ou o motivo de não servir. */
function parseRate(key: RateKey, text: string): { value: number | null; error: string | null } {
  if (text.trim() === "") return { value: null, error: null };
  const { min, max } = RATES[key];
  const value = parseDecimal(text);
  if (value === null || value < min || value > max) {
    return { value: null, error: `Use um número de ${min} a ${max}.` };
  }
  return { value, error: null };
}

type ObjectiveSheetProps = {
  open: boolean;
  onClose: () => void;
  /** Sem objetivo, a folha cria um; com ele, troca a meta e as premissas. */
  objective: Objective | null;
  defaults: ObjectivesDefaults;
  /** Já existe meta de renda: a nova vira mais um degrau, e a folha diz isso. */
  hasIncomeGoal: boolean;
};

/**
 * Criar ou editar um objetivo. A meta é o único campo obrigatório; cada
 * premissa começa no padrão (a folha diz qual e de onde vem) e quem quiser
 * trocar digita a sua. Campo vazio volta ao padrão.
 */

/** De onde vem o aporte da conta, dito embaixo do interruptor. */
function contributionHint(own: boolean, keepIncome: boolean): string {
  if (own) {
    return "A conta usa o valor abaixo, corrigido pela inflação a cada mês.";
  }
  if (keepIncome) {
    return "A conta usa a média do dinheiro novo dos últimos 12 meses, do livro: compras menos vendas.";
  }
  return "A conta usa a média do dinheiro novo dos últimos 12 meses, do livro: compras menos vendas e menos os proventos, que a rentabilidade já conta.";
}

/** O que a folha tem digitado, fora as premissas de taxa. */
type FormValues = {
  kind: ObjectiveKind;
  assetClass: AssetClass;
  mode: IncomeMode;
  target: number;
  deadline: string;
  ownContribution: boolean;
  contribution: number;
  keepIncome: boolean;
};

/** O `PATCH`: toda premissa vai, `null` volta ao padrão. */
function updateBody(form: FormValues, rates: Partial<Record<RateKey, number | null>>): UpdateObjectiveRequest {
  return {
    target: form.target,
    monthly_contribution: form.ownContribution ? form.contribution : null,
    reinvest_income: form.keepIncome ? false : null,
    ...rates,
    ...(form.kind === "monthly_income" ? { income_mode: form.mode } : {}),
    target_date: form.deadline === "" ? null : form.deadline,
  };
}

/** O `POST`: só vai o que a pessoa informou; o resto fica no padrão. */
function createBody(form: FormValues, rates: Partial<Record<RateKey, number | null>>): CreateObjectiveRequest {
  const informed = Object.fromEntries(Object.entries(rates).filter(([, v]) => v !== null));
  return {
    kind: form.kind,
    target: form.target,
    ...(form.kind === "class_value" ? { asset_class: form.assetClass } : {}),
    ...(form.kind === "monthly_income" ? { income_mode: form.mode } : {}),
    ...(form.deadline === "" ? {} : { target_date: form.deadline }),
    ...(form.ownContribution ? { monthly_contribution: form.contribution } : {}),
    ...(form.keepIncome ? { reinvest_income: false } : {}),
    ...informed,
  };
}

type SheetDeadlineProps = {
  id: string;
  value: string;
  /** O erro do mês, só depois de sair do campo. */
  error: string | null;
  onChange: (month: string) => void;
  onBlur: () => void;
};

/** O prazo da folha: opcional; mês de hoje ou passado diz qual mês vale. */
function SheetDeadline({ id, value, error, onChange, onBlur }: Readonly<SheetDeadlineProps>) {
  const hintId = `${id}-hint`;
  return (
    <div className="field">
      <label htmlFor={id} className="field__label">
        Prazo (opcional)
      </label>
      <input
        id={id}
        type="month"
        className="text-input"
        value={value}
        aria-invalid={error ? true : undefined}
        aria-describedby={hintId}
        onChange={(event) => onChange(event.currentTarget.value)}
        onBlur={onBlur}
      />
      {error ? (
        <span id={hintId} className="rule-row__error" role="alert">
          {error}
        </span>
      ) : (
        <span id={hintId} className="field__hint">
          Com um prazo, o Prumo mostra quanto aportar por mês para chegar lá, em três cenários.
        </span>
      )}
    </div>
  );
}

/** O que a folha mede: os três tipos de valor e renda, mais "ganhar de um índice" (outra tabela, outra forma). */
type SheetKind = ObjectiveKind | "benchmark";

type KindFieldProps = { id: string; kind: SheetKind; onChange: (kind: SheetKind) => void; hasIncomeGoal: boolean };

/** "O que medir": o primeiro campo da folha nova. */
function KindField({ id, kind, onChange, hasIncomeGoal }: Readonly<KindFieldProps>) {
  return (
    <div className="field">
      <label htmlFor={id} className="field__label">
        O que medir
      </label>
      <select id={id} className="text-input" value={kind} onChange={(event) => onChange(event.target.value as SheetKind)}>
        <option value="net_worth">Patrimônio total</option>
        <option value="class_value">Valor numa classe</option>
        <option value="monthly_income">Renda mensal</option>
        <option value="benchmark">Ganhar de um índice</option>
      </select>
      {kind === "monthly_income" && hasIncomeGoal && (
        <p className="field__hint">Você já tem meta de renda: esta vira mais um degrau, e cada uma mostra o quanto falta para ela.</p>
      )}
    </div>
  );
}

export function ObjectiveSheet({ open, onClose, objective, defaults, hasIncomeGoal }: Readonly<ObjectiveSheetProps>) {
  const ids = {
    kind: useId(),
    class: useId(),
    mode: useId(),
    target: useId(),
    targetHint: useId(),
    deadline: useId(),
    ownContribution: useId(),
    contribution: useId(),
    reinvest: useId(),
    rate: useId(),
  };
  const editing = objective !== null;
  const [sheetKind, setSheetKind] = useState<SheetKind>("net_worth");
  const kind: ObjectiveKind = sheetKind === "benchmark" ? "net_worth" : sheetKind;
  const [assetClass, setAssetClass] = useState<AssetClass>("br_reits");
  const [mode, setMode] = useState<IncomeMode>("average");
  const [target, setTarget] = useState(0);
  const [deadline, setDeadline] = useState("");
  const [deadlineTouched, setDeadlineTouched] = useState(false);
  const [ownContribution, setOwnContribution] = useState(false);
  const [contribution, setContribution] = useState(0);
  const [keepIncome, setKeepIncome] = useState(false);
  const [rates, setRates] = useState<RateFields>(EMPTY_RATES);
  const create = useCreateObjective();
  const update = useUpdateObjective();
  const toast = useToast();
  const money = useMoney();

  // Cada abertura parte do que está salvo, não do que ficou digitado na anterior.
  useEffect(() => {
    if (!open) return;
    const p = objective?.premises;
    setSheetKind(objective?.kind ?? "net_worth");
    setAssetClass(objective?.asset_class ?? "br_reits");
    setMode(objective?.income_mode ?? "average");
    setTarget(objective?.target ?? 0);
    setDeadline(objective?.target_date ?? "");
    setDeadlineTouched(false);
    setOwnContribution((p?.monthly_contribution ?? null) !== null);
    setContribution(p?.monthly_contribution ?? 0);
    setKeepIncome(p?.reinvest_income === false);
    setRates({
      real_return: percentToField(p?.real_return ?? null),
      inflation: percentToField(p?.inflation ?? null),
      income_growth: percentToField(p?.income_growth ?? null),
      income_yield: percentToField(p?.income_yield ?? null),
      scenario_spread: percentToField(p?.scenario_spread ?? null),
    });
    create.reset();
    update.reset();
    // `create` e `update` mudam de identidade a cada render; só a abertura importa.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, objective]);

  const income = kind === "monthly_income";
  const shown: RateKey[] = income
    ? ["inflation", "income_growth", "income_yield", "scenario_spread"]
    : ["real_return", "inflation", "income_yield", "scenario_spread"];
  const checks = Object.fromEntries(shown.map((key) => [key, parseRate(key, rates[key])])) as Partial<
    Record<RateKey, ReturnType<typeof parseRate>>
  >;
  const deadlineProblem = deadline === "" ? null : deadlineError(deadline, currentMonth());
  const valid = target > 0 && deadlineProblem === null && shown.every((key) => !checks[key]?.error);
  const pending = create.isPending || update.isPending;
  const error = create.error ?? update.error;

  const defaultHint: Record<RateKey, string> = {
    real_return: `${formatPercent(defaults.real_return_percent, 2)}: ${returnDefaultText(defaults.return_source, defaults.cdi_year)}`,
    inflation: `${formatPercent(defaults.inflation_percent, 2)}: ${inflationSourceText(defaults.inflation_source, defaults)}`,
    income_growth: `${formatPercent(defaults.income_growth_percent, 2)}: sem crescimento real`,
    income_yield: `${formatPercent(defaults.income_yield_percent, 2)}: o da carteira de hoje (num objetivo de classe, o da classe)`,
    scenario_spread: `${formatPoints(defaults.scenario_spread_percent)} ao ano para cada lado`,
  };

  const submit = (event: SubmitEvent) => {
    event.preventDefault();
    if (!valid || pending) return;
    const done = (message: string) => ({
      onSuccess: () => {
        toast({ tone: "success", message });
        onClose();
      },
    });
    const form: FormValues = { kind, assetClass, mode, target, deadline, ownContribution, contribution, keepIncome };
    const values = Object.fromEntries(shown.map((key) => [key, checks[key]?.value ?? null])) as Partial<Record<RateKey, number | null>>;
    if (objective) {
      update.mutate({ id: objective.id, body: updateBody(form, values) }, done("Objetivo salvo."));
      return;
    }
    create.mutate(createBody(form, values), done("Objetivo criado."));
  };

  if (!editing && sheetKind === "benchmark") {
    return (
      <Sheet open={open} onClose={onClose} title="Novo objetivo" description={BENCHMARK_SHEET_DESCRIPTION}>
        <div className="asset-form">
          <KindField id={ids.kind} kind={sheetKind} onChange={setSheetKind} hasIncomeGoal={hasIncomeGoal} />
        </div>
        <BenchmarkForm objective={null} onDone={onClose} />
      </Sheet>
    );
  }

  return (
    <Sheet
      open={open}
      onClose={onClose}
      title={editing ? "Editar objetivo" : "Novo objetivo"}
      description="A data sai de uma conta com premissas. Cada uma começa no padrão, que a folha diz qual é; troque as que quiser."
    >
      <form className="asset-form" onSubmit={submit} noValidate>
        {editing ? (
          <p className="objective-form__fixed">
            <strong>{objectiveName(objective)}</strong>
            <span className="field__hint"> O tipo e a classe não mudam. Para trocar, crie outro objetivo.</span>
          </p>
        ) : (
          <>
            <KindField id={ids.kind} kind={sheetKind} onChange={setSheetKind} hasIncomeGoal={hasIncomeGoal} />
            {kind === "class_value" && (
              <div className="field">
                <label htmlFor={ids.class} className="field__label">
                  Classe
                </label>
                <select
                  id={ids.class}
                  className="text-input"
                  value={assetClass}
                  onChange={(event) => setAssetClass(event.target.value as AssetClass)}
                >
                  {ASSET_CLASSES.map((c) => (
                    <option key={c} value={c}>
                      {CLASS_META[c].label}
                    </option>
                  ))}
                </select>
              </div>
            )}
          </>
        )}

        {income && (
          <div className="field">
            <label htmlFor={ids.mode} className="field__label">
              Como a renda conta
            </label>
            <select id={ids.mode} className="text-input" value={mode} onChange={(event) => setMode(event.target.value as IncomeMode)}>
              <option value="average">A média por mês</option>
              <option value="floor">Todo mês: o menor mês de 12</option>
            </select>
            <span className="field__hint">
              {mode === "floor"
                ? "Todo mês: o menor mês do ano precisa chegar à meta. A meta só conta quando o pior mês de 12 seguidos chega ao valor."
                : "Média por mês: a soma do ano ÷ 12. Um mês fraco é compensado por um forte."}
            </span>
          </div>
        )}

        <MoneyInput
          id={ids.target}
          label={income ? "Meta por mês" : "Meta"}
          value={target}
          onChange={setTarget}
          focusOnMount={!money.hidden}
        />
        <p id={ids.targetHint} className="field__hint objective-form__hint">
          Em reais de hoje: o poder de compra de agora. A leitura em reais da época aparece ao lado, na tela.
        </p>

        <SheetDeadline
          id={ids.deadline}
          value={deadline}
          error={deadlineTouched ? deadlineProblem : null}
          onChange={setDeadline}
          onBlur={() => setDeadlineTouched(true)}
        />

        <fieldset className="objective-form__premise">
          <legend className="field__label">Aporte por mês, em reais de hoje</legend>
          <div className="switch-row">
            <label htmlFor={ids.ownContribution} className="switch-row__label">
              Informar o meu aporte{" "}
              <span className="field__hint">{contributionHint(ownContribution, keepIncome)}</span>
            </label>
            <input
              id={ids.ownContribution}
              type="checkbox"
              role="switch"
              className="switch"
              checked={ownContribution}
              onChange={(event) => setOwnContribution(event.target.checked)}
            />
          </div>
          {ownContribution && (
            <MoneyInput id={ids.contribution} label="Aporte por mês" value={contribution} onChange={setContribution} />
          )}
        </fieldset>

        <fieldset className="objective-form__premise">
          <legend className="field__label">Proventos</legend>
          <div className="switch-row">
            <label htmlFor={ids.reinvest} className="switch-row__label">
              Retirar os proventos todo mês{" "}
              <span className="field__hint">
                {keepIncome
                  ? "Os proventos saem da carteira: o valor anda só pelo preço e a renda só cresce com o aporte."
                  : "O padrão: os proventos são reinvestidos e compram mais renda."}
              </span>
            </label>
            <input
              id={ids.reinvest}
              type="checkbox"
              role="switch"
              className="switch"
              checked={keepIncome}
              onChange={(event) => setKeepIncome(event.target.checked)}
            />
          </div>
        </fieldset>

        <fieldset className="objective-form__premise">
          <legend className="field__label">Taxas (em branco = o padrão)</legend>
          <div className="objective-form__grid">
            {shown.map((key) => {
              const id = `${ids.rate}-${key}`;
              const check = checks[key];
              return (
                <div key={key} className="field">
                  <label htmlFor={id} className="field__label">
                    {RATES[key].label}
                  </label>
                  <input
                    id={id}
                    className="text-input"
                    inputMode="decimal"
                    placeholder="padrão"
                    value={rates[key]}
                    aria-invalid={check?.error ? true : undefined}
                    aria-describedby={`${id}-hint`}
                    onChange={(event) => setRates((current) => ({ ...current, [key]: event.target.value }))}
                  />
                  <span id={`${id}-hint`} className={check?.error ? "rule-row__error" : "field__hint"} role={check?.error ? "alert" : undefined}>
                    {check?.error ?? `Padrão: ${defaultHint[key]}.`}
                  </span>
                </div>
              );
            })}
          </div>
        </fieldset>

        {error && (
          <p className="form-error" role="alert">
            {errorMessage(error)}
          </p>
        )}
        <MagneticButton type="submit" disabled={!valid} loading={pending}>
          {editing ? "Salvar objetivo" : "Criar objetivo"}
        </MagneticButton>
      </form>
    </Sheet>
  );
}
