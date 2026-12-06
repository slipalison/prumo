import { useId, useState, type SubmitEvent } from "react";
import { errorMessage } from "../../api/client";
import { useBenchmarkObjectives, useCreateBenchmark, useUpdateBenchmark } from "../../api/benchmarkQueries";
import type { BenchmarkIndex, BenchmarkObjective, BenchmarkRule, BenchmarkWindowKey } from "../../api/benchmarkTypes";
import { MagneticButton } from "../../components/MagneticButton";
import { Term } from "../../components/Term";
import { useToast } from "../../components/toastContext";
import { benchmarkName, checkValue, INDEX_OPTIONS, targetName, todayIso, windowPhrase, windowWarning, WINDOW_OPTIONS } from "./benchmarkStory";
import "./benchmark.css";

/** O valor de partida de cada regra: 100% do CDI; 6 pontos no IPCA; o próprio índice nos outros. */
function startValue(index: BenchmarkIndex, rule: BenchmarkRule): string {
  if (rule === "percent_of") return "100";
  return index === "ipca" ? "6" : "0";
}

/** O termo do glossário de cada índice. */
const INDEX_TERM: Record<BenchmarkIndex, string> = { cdi: "cdi", ipca: "ipca", ibov: "ibovespa", ifix: "ifix", sp500_brl: "sp500" };

/** Como a folha escreve as janelas que começam numa data. */
const WINDOW_CHOICE: Partial<Record<BenchmarkWindowKey, string>> = {
  since_start: "Desde o começo da carteira",
  since_created: "Desde que criei este objetivo",
};

type BenchmarkFormProps = {
  /** Sem objetivo, cria; com ele, troca o valor e a janela (o índice e a regra ficam). */
  objective: BenchmarkObjective | null;
  onDone: () => void;
};

/**
 * Os campos do objetivo "ganhar de um índice" (telas-e § 1): índice, regra
 * (só no CDI), valor e janela principal, com a frase de confirmação embaixo.
 * Meta em reais, prazo e aporte não se aplicam a este tipo.
 */
export function BenchmarkForm({ objective, onDone }: Readonly<BenchmarkFormProps>) {
  const ids = { index: useId(), rule: useId(), value: useId(), window: useId() };
  const toast = useToast();
  const list = useBenchmarkObjectives();
  const create = useCreateBenchmark();
  const update = useUpdateBenchmark();
  const [index, setIndex] = useState<BenchmarkIndex>(objective?.index_code ?? "cdi");
  const [rule, setRule] = useState<BenchmarkRule>(objective?.rule ?? "percent_of");
  const [text, setText] = useState(objective ? String(objective.value).replace(".", ",") : "100");
  const [touched, setTouched] = useState(false);
  const [mainKey, setMainKey] = useState<BenchmarkWindowKey>(objective?.main_window ?? "12m");
  const editing = objective !== null;
  const check = checkValue(rule, text);
  const pending = create.isPending || update.isPending;
  const error = create.error ?? update.error;
  const others = (list.data?.objectives ?? []).filter((o) => o.id !== objective?.id);
  const repeated = check.value !== null && others.some((o) => o.index_code === index && o.rule === rule && o.value === check.value);
  const seriesStart = list.data?.objectives.find((o) => o.series_start)?.series_start ?? null;
  const warning = windowWarning(mainKey, seriesStart, todayIso());
  const hint = INDEX_OPTIONS.find((o) => o.id === index)?.hint ?? "";
  const target = check.value === null ? null : targetName(index, rule, check.value);

  const pickIndex = (next: BenchmarkIndex) => {
    setIndex(next);
    const nextRule = next === "cdi" ? rule : "spread";
    setRule(nextRule);
    setText(startValue(next, nextRule));
    setTouched(false);
  };
  const pickRule = (next: BenchmarkRule) => {
    setRule(next);
    setText(startValue(index, next));
    setTouched(false);
  };

  const submit = (event: SubmitEvent) => {
    event.preventDefault();
    setTouched(true);
    if (check.value === null || pending) return;
    const done = (message: string) => ({
      onSuccess: () => {
        toast({ tone: "success", message });
        onDone();
      },
    });
    if (objective) {
      update.mutate({ id: objective.id, body: { value: check.value, main_window: mainKey } }, done("Objetivo salvo."));
      return;
    }
    create.mutate({ index_code: index, rule, value: check.value, main_window: mainKey }, done("Objetivo criado."));
  };

  const shownError = touched ? check.error : null;
  return (
    <form className="asset-form benchmark-form" onSubmit={submit} noValidate>
      {editing ? (
        <p className="objective-form__fixed">
          <strong>{benchmarkName(objective)}</strong>
          <span className="field__hint"> O índice e a regra não mudam. Para trocar, crie outro objetivo.</span>
          {objective.achievement && (
            <span className="field__hint">
              {" "}
              Trocar o valor ou a janela apaga a conquista: o objetivo volta para em andamento e é apurado de novo no fechamento do mês.
            </span>
          )}
        </p>
      ) : (
        <>
          <div className="field">
            <label htmlFor={ids.index} className="field__label">
              Índice
            </label>
            <select id={ids.index} className="text-input" value={index} aria-describedby={`${ids.index}-hint`} onChange={(event) => pickIndex(event.target.value as BenchmarkIndex)}>
              {INDEX_OPTIONS.map((o) => (
                <option key={o.id} value={o.id}>
                  {o.label}
                </option>
              ))}
            </select>
            <span id={`${ids.index}-hint`} className="field__hint">
              <Term id={INDEX_TERM[index]}>{INDEX_OPTIONS.find((o) => o.id === index)?.label ?? index}</Term>: {hint}
            </span>
          </div>
          {index === "cdi" ? (
            <fieldset className="benchmark-form__rule">
              <legend className="field__label">Como comparar</legend>
              {(
                [
                  ["percent_of", "Um percentual do CDI", "ex.: 110% do CDI"],
                  ["spread", "O CDI mais uma taxa ao ano", "ex.: CDI + 2% ao ano"],
                ] as const
              ).map(([id, name, example]) => (
                <div key={id} className="ceiling-option">
                  <input id={`${ids.rule}-${id}`} type="radio" name={ids.rule} className="ceiling-option__radio" checked={rule === id} onChange={() => pickRule(id)} />
                  <label htmlFor={`${ids.rule}-${id}`} className="ceiling-option__label">
                    <span className="ceiling-option__name">{name}</span>
                    <span className="ceiling-option__hint">{example}</span>
                  </label>
                </div>
              ))}
            </fieldset>
          ) : (
            <p className="field__hint benchmark-form__rule-fixed">O índice mais uma taxa ao ano; 0 é o próprio índice.</p>
          )}
        </>
      )}

      <div className="field">
        <label htmlFor={ids.value} className="field__label">
          {rule === "percent_of" ? "Percentual do CDI" : "Acima do índice"}
        </label>
        <div className="benchmark-form__value">
          <input
            id={ids.value}
            className="text-input"
            inputMode="decimal"
            value={text}
            aria-invalid={shownError ? true : undefined}
            aria-describedby={`${ids.value}-hint`}
            onChange={(event) => setText(event.target.value)}
            onBlur={() => setTouched(true)}
          />
          <span className="benchmark-form__suffix">{rule === "percent_of" ? "% do CDI" : "% ao ano"}</span>
        </div>
        {shownError ? (
          <span id={`${ids.value}-hint`} className="rule-row__error" role="alert">
            {shownError}
          </span>
        ) : (
          <span id={`${ids.value}-hint`} className="field__hint">
            {rule === "percent_of"
              ? "Cada dia útil, o CDI do dia vezes o percentual: 110% do CDI rende um décimo a mais que o CDI."
              : "Composta, como nos títulos atrelados: IPCA + 6% ao ano é (1 + IPCA) × 1,06 em um ano."}
          </span>
        )}
        {repeated && target && <span className="field__hint">Você já acompanha {target}.</span>}
      </div>

      <div className="field">
        <label htmlFor={ids.window} className="field__label">
          Janela principal
        </label>
        <select id={ids.window} className="text-input" value={mainKey} aria-describedby={`${ids.window}-hint`} onChange={(event) => setMainKey(event.target.value as BenchmarkWindowKey)}>
          {WINDOW_OPTIONS.map((o) => (
            <option key={o.id} value={o.id}>
              {WINDOW_CHOICE[o.id] ?? o.label}
            </option>
          ))}
        </select>
        <span id={`${ids.window}-hint`} className="field__hint">
          A janela do título e da conquista. As outras cinco aparecem sempre ao lado.
        </span>
        {warning && <span className="field__hint">{warning}</span>}
      </div>

      {target && (
        <output className="benchmark-form__confirm" htmlFor={`${ids.value} ${ids.window}`}>
          Você vai acompanhar a carteira contra <strong>{target}</strong>, olhando <strong>{windowPhrase(mainKey).replace(/^nos /, "os ")}</strong>.
        </output>
      )}

      {error && (
        <p className="form-error" role="alert">
          {errorMessage(error)}
        </p>
      )}
      <MagneticButton type="submit" disabled={check.value === null} loading={pending}>
        {editing ? "Salvar alterações" : "Criar objetivo"}
      </MagneticButton>
    </form>
  );
}
