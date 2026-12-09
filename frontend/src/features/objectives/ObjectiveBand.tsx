import { motion } from "motion/react";
import { useId, useState } from "react";
import { errorMessage } from "../../api/client";
import { useDeleteObjective, useObjectiveNeed, useUpdateObjective } from "../../api/objectivesQueries";
import type { Objective, ObjectivesDefaults } from "../../api/objectivesTypes";
import { GlassCard } from "../../components/GlassCard";
import { InfoTip } from "../../components/InfoTip";
import { IconAlert, IconArrowRight, IconEdit, IconTrash } from "../../components/icons";
import { MagneticButton } from "../../components/MagneticButton";
import { Reveal } from "../../components/Reveal";
import { Segmented } from "../../components/Segmented";
import { Term } from "../../components/Term";
import { useToast } from "../../components/toastContext";
import { formatPercent } from "../../lib/format";
import { chartGrow } from "../../lib/motion";
import { formatMonth, objectiveName, premiseRows, targetText } from "../../lib/objectives";
import { useMoney } from "../../lib/privacy";
import { useEntrance } from "../../lib/useEntrance";
import { askedDeadline, currentMonth, forecastAhead, forecastText, missingStory, oneBasisText, premiseWarnings, receivedEtaText, whenText, type MissingStory } from "./needStory";
import { DeadlineBlock, WhatIfBlock } from "./ObjectiveNeed";
import { dateRows, premiseSummary } from "./objectivesStory";
import { ProjectionChart, type CurveBasis } from "./ProjectionChart";
import { bandAnchor } from "./scoreboardStory";

/** Editar e remover (com a confirmação no lugar). */
export function ObjectiveActions({ objective, onEdit }: Readonly<{ objective: Objective; onEdit: (objective: Objective) => void }>) {
  const toast = useToast();
  const remove = useDeleteObjective();
  const [asking, setAsking] = useState(false);
  const name = objectiveName(objective);
  const confirmRemove = () =>
    remove.mutate(objective.id, {
      onSuccess: () => toast({ tone: "success", message: "Objetivo removido." }),
      onError: (error) => toast({ tone: "error", message: errorMessage(error) }),
    });
  return (
    <div className="objective-card__actions-wrap">
      <div className="objective-card__actions">
        <button type="button" className="icon-btn icon-btn--sm" aria-label={`Editar objetivo: ${name}`} onClick={() => onEdit(objective)}>
          <IconEdit />
        </button>
        <button
          type="button"
          className="icon-btn icon-btn--sm icon-btn--danger"
          aria-label={`Remover objetivo: ${name}`}
          onClick={() => setAsking(true)}
        >
          <IconTrash />
        </button>
      </div>
      {asking && (
        <fieldset className="income-confirm" aria-label={`Confirmar remoção: ${name}`}>
          <span>Remover este objetivo?</span>
          <MagneticButton variant="danger" magnetic={false} loading={remove.isPending} onClick={confirmRemove}>
            Remover
          </MagneticButton>
          <MagneticButton variant="ghost" magnetic={false} onClick={() => setAsking(false)}>
            Manter
          </MagneticButton>
        </fieldset>
      )}
    </div>
  );
}

/** A barra de hoje (na renda, a do recebido ou da estimativa, com a etiqueta) e a legenda. */
export function ObjectiveProgress({ objective, index }: Readonly<{ objective: Objective; index: number }>) {
  const money = useMoney();
  const enter = useEntrance();
  const name = objectiveName(objective);
  const target = targetText(objective, money);
  const income = objective.kind === "monthly_income";
  const estimate = objective.basis === "estimate";
  const shown = Math.min(Math.max(objective.percent, 0), 100);
  const current = income ? `${money.brl(objective.current)} por mês` : money.brl(objective.current);
  return (
    <>
      <div // NOSONAR: o preenchimento é um degradê com brilho que cresce com mola (Motion); <progress> não aceita filho visível nem tem estilo comum entre navegadores.
        className="objective-progress"
        role="progressbar"
        aria-label={`Progresso: ${name}`}
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={Math.round(shown)}
        aria-valuetext={`${current} de ${target}, ${formatPercent(objective.percent, 1)}${estimate ? ", pela estimativa" : ""}`}
      >
        <motion.div
          className="objective-progress__fill"
          initial={enter({ width: "0%" })}
          animate={{ width: `${shown}%` }}
          transition={chartGrow(index)}
        />
      </div>
      <p className="objective-card__legend">
        <strong>{formatPercent(objective.percent, 1)}</strong> · {current} de {target}
        {income && <span className="income-tag"> {estimate ? "estimativa" : "recebido"}</span>}
      </p>
    </>
  );
}

/** O ponto focal de "Quanto falta": o número grande ou a frase inteira (na renda, pelo recebido). */
function MissingLead({ story }: Readonly<{ story: MissingStory }>) {
  if (story.amount) {
    return (
      <p className="objective-band__lead">
        {story.lead}
        <strong className="objective-band__amount">{story.amount}</strong>
        <span className="objective-band__note">{story.note}</span>
      </p>
    );
  }
  return (
    <p className="objective-band__lead">
      <strong className="objective-band__amount objective-band__amount--sentence">{story.lead}</strong>
      <span className="objective-band__note">{story.note}</span>
    </p>
  );
}

/** A leitura da curva: reais de hoje primeiro e aberta (decisão 5), reais da época ao lado. */
const BASIS_OPTIONS: ReadonlyArray<{ id: CurveBasis; label: string }> = [
  { id: "today", label: "Reais de hoje" },
  { id: "nominal", label: "Reais da época" },
];

type BandProps = {
  objective: Objective;
  defaults: ObjectivesDefaults;
  onEdit: (objective: Objective) => void;
  index: number;
  /** "Degrau 2 de 3" quando há outros objetivos do mesmo tipo. */
  step?: string | null;
};

/**
 * Um objetivo em andamento, numa faixa de largura inteira (telas-f1 § 1): o
 * cabeçalho com a meta e o prazo; quanto falta (o ponto focal), quando chega e
 * o aporte para o prazo lado a lado; o "e se"; as premissas e os avisos. O DOM
 * segue a ordem da leitura. O prazo "só para ver" é desta faixa e não grava
 * nada até "Guardar este prazo".
 */
export function ObjectiveBand({ objective, defaults, onEdit, index, step = null }: Readonly<BandProps>) {
  const money = useMoney();
  const toast = useToast();
  const update = useUpdateObjective();
  const ids = { missing: useId(), when: useId(), premises: useId() };
  const [basis, setBasis] = useState<CurveBasis>("today");
  const [draft, setDraft] = useState<string | null>(null);
  const today = currentMonth();
  const saved = objective.target_date;
  const asked = askedDeadline(draft, saved, today);
  const need = useObjectiveNeed(objective.id, asked);
  const deadline = asked ?? saved;

  const { scenarios, curve, assumptions } = objective;
  const name = objectiveName(objective);
  const income = objective.kind === "monthly_income";
  // A previsão já passa da meta e o recebido não: a data é a do recebido, sem aporte (decisão do dono, 2026-12-04).
  const covered = forecastAhead(objective);
  const story = missingStory(objective, money);
  const forecast = forecastText(objective, money);
  const oneBasis = covered ? null : oneBasisText(objective, money);
  const epoch = !income && need.data?.missing_nominal != null && need.data.deadline && !need.data.deadline_passed ? need.data : null;
  const rows = assumptions ? premiseRows(objective, assumptions, money, defaults) : [];
  const warnings = assumptions ? premiseWarnings(objective, assumptions, money) : [];
  const dates = scenarios && !covered ? dateRows(scenarios, basis) : [];
  const projection = scenarios ? scenarios.base[basis] : objective.projection;
  const title = (covered ? receivedEtaText(objective) : null) ?? whenText(projection, deadline, money, income);

  const save = (month: string) =>
    update.mutate(
      { id: objective.id, body: { target_date: month } },
      {
        onSuccess: () => {
          toast({ tone: "success", message: "Prazo guardado." });
          setDraft(null);
        },
        onError: (error) => toast({ tone: "error", message: errorMessage(error) }),
      },
    );

  return (
    <Reveal as="li" index={index}>
      <GlassCard as="article" className="objective-band" aria-label={name} id={bandAnchor(objective.id)} tabIndex={-1}>
        <header className="objective-band__head">
          <div>
            <h3 className="objective-card__name">
              {name}
              {step && (
                <>
                  {" "}
                  <span className="objective-step">{step}</span>
                </>
              )}
            </h3>
            <p className="objective-card__target">
              Meta de <strong>{targetText(objective, money)}</strong> em reais de hoje ·{" "}
              {saved ? (
                <>
                  <Term id="prazo-desejado">prazo</Term> {formatMonth(saved)}
                </>
              ) : (
                <>
                  sem <Term id="prazo-desejado">prazo</Term>
                </>
              )}
            </p>
          </div>
          <div className="objective-band__head-actions">
            <a className="btn btn--ghost objective-band__strategies" href={`#/planejar/estrategias?objetivo=${encodeURIComponent(objective.id)}`}>
              Estratégias deste objetivo <IconArrowRight width={16} height={16} aria-hidden="true" />
            </a>
            <ObjectiveActions objective={objective} onEdit={onEdit} />
          </div>
        </header>

        <div className="objective-band__grid">
          <section className="objective-band__block objective-band__missing" aria-labelledby={ids.missing}>
            <p id={ids.missing} className="objective-band__kicker">
              Quanto falta
            </p>
            <MissingLead story={story} />
            {forecast && <p className={covered ? "objective-band__covered" : "objective-band__one-basis"}>{forecast}</p>}
            {oneBasis && <p className="objective-band__one-basis">{oneBasis}</p>}
            <ObjectiveProgress objective={objective} index={index} />
            {(story.rows.length > 0 || epoch) && (
              <dl className="objective-premises" aria-label={`Quanto falta em outras bases: ${name}`}>
                {epoch && (
                  <div className="objective-premises__row">
                    <dt>
                      <Term id="real-nominal">Em reais da época</Term>, até {formatMonth(epoch.deadline)}
                    </dt>
                    <dd>{money.brl(epoch.missing_nominal ?? 0)}</dd>
                  </div>
                )}
                {story.rows.map((row) => (
                  <div key={row.id} className={row.id === "below" ? "objective-premises__row objective-premises__row--list" : "objective-premises__row"}>
                    <dt>{row.label}</dt>
                    <dd>{row.value}</dd>
                  </div>
                ))}
              </dl>
            )}
          </section>

          <section className="objective-band__block objective-band__when" aria-labelledby={ids.when}>
            <p id={ids.when} className="objective-band__kicker">
              Quando chega
            </p>
            <h4 className="objective-card__eta">{title}</h4>
            {curve && curve.points.length > 1 && (
              <>
                <div className="proj-basis-row">
                  <span className="proj-basis-row__label">
                    <Term id="real-nominal">Leitura da curva</Term>
                  </span>
                  <Segmented<CurveBasis>
                    label={`Leitura da curva: ${name}`}
                    options={BASIS_OPTIONS}
                    value={basis}
                    onChange={setBasis}
                    className="proj-basis"
                  />
                </div>
                <ProjectionChart
                  curve={curve}
                  target={objective.target}
                  basis={basis}
                  perMonth={income}
                  name={name}
                  eta={scenarios ? scenarios.base[basis] : null}
                  deadline={deadline}
                />
              </>
            )}
            {dates.length > 0 && (
              <dl className="objective-premises objective-dates" aria-label={`Outras datas: ${name}`}>
                {dates.map((row) => (
                  <div key={row.id} className="objective-premises__row">
                    <dt>{row.label}</dt>
                    <dd>{row.value}</dd>
                  </div>
                ))}
              </dl>
            )}
          </section>

          {!covered && (
            <DeadlineBlock
              objective={objective}
              need={need}
              draft={draft}
              onDraft={setDraft}
              today={today}
              saving={update.isPending}
              onSave={save}
            />
          )}
        </div>

        <WhatIfBlock objective={objective} need={need} />

        {assumptions && rows.length > 0 && (
          <footer className="objective-band__foot">
            <fieldset className="objective-premises-line" aria-labelledby={ids.premises}>
              <legend id={ids.premises} className="sr-only">{`Premissas da conta: ${name}`}</legend>
              <span className="objective-premises__head">
                Premissas
                <InfoTip label={`Todas as premissas e de onde vem cada uma: ${name}`} align="start">
                  <ul className="objective-premises__sources">
                    {rows.map((row) => (
                      <li key={row.id}>
                        <strong>{row.label}:</strong> {row.value}
                        {row.informed ? " (sua)" : ""}. {row.source.charAt(0).toUpperCase() + row.source.slice(1)}.
                      </li>
                    ))}
                  </ul>
                </InfoTip>
              </span>
              <span className="objective-premises-line__text">{premiseSummary(objective, assumptions, money)}</span>
            </fieldset>
            {warnings.length > 0 && (
              <ul className="objective-warnings" aria-label={`Avisos das premissas: ${name}`}>
                {warnings.map((warning) => (
                  <li key={warning} className="objective-warnings__item">
                    <IconAlert width={16} height={16} aria-hidden="true" />
                    <span>{warning}</span>
                  </li>
                ))}
              </ul>
            )}
          </footer>
        )}
      </GlassCard>
    </Reveal>
  );
}
