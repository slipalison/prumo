import { useEffect, useMemo, useState } from "react";
import { errorMessage } from "../../api/client";
import { useSaveGoals } from "../../api/queries";
import type { AssetClass, GoalTargets, Portfolio } from "../../api/types";
import { Delta } from "../../components/Delta";
import { Donut } from "../../components/Donut";
import { InfoTip } from "../../components/InfoTip";
import { Grid, Page, PageHeader, Panel } from "../../components/Layout";
import { MagneticButton } from "../../components/MagneticButton";
import { Term } from "../../components/Term";
import { useToast } from "../../components/toastContext";
import { ASSET_CLASSES, CLASS_META, classColor } from "../../lib/assetClasses";
import { cx } from "../../lib/cx";
import { formatPercent } from "../../lib/format";
import { balanceTargets, isComplete, PRESETS, sameTargets, sumTargets, targetsFromClasses } from "../../lib/goals";
import { ConcentrationLimitCard } from "../allocation/ConcentrationLimitCard";
import { composition, goalGap, pointsMagnitude, trackPosition } from "./goalsStory";
import { SumRing } from "./SumRing";

type GoalsScreenProps = { portfolio: Portfolio };

export function GoalsScreen({ portfolio }: Readonly<GoalsScreenProps>) {
  const saved = useMemo(() => targetsFromClasses(portfolio.classes), [portfolio.classes]);
  const [draft, setDraft] = useState<GoalTargets>(saved);
  const [touched, setTouched] = useState(false);
  const save = useSaveGoals();
  const toast = useToast();

  // Enquanto a pessoa não mexeu, a tela acompanha o que o servidor diz.
  useEffect(() => {
    if (!touched) setDraft(saved);
  }, [saved, touched]);

  const sum = sumTargets(draft);
  const complete = isComplete(draft);
  const dirty = !sameTargets(draft, saved);
  const parts = composition(draft);
  const current = Object.fromEntries(portfolio.classes.map((c) => [c.asset_class, c.current_percent])) as Record<
    AssetClass,
    number
  >;

  const change = (next: GoalTargets) => {
    setTouched(true);
    setDraft(next);
  };

  const submit = () => {
    save.mutate(draft, {
      onSuccess: () => {
        setTouched(false);
        toast({ tone: "success", message: "Metas salvas. O próximo aporte já segue elas." });
      },
      onError: (error) => toast({ tone: "error", message: errorMessage(error) }),
    });
  };

  return (
    <Page className="goals">
      <PageHeader
        title="Quanto você quer em cada classe?"
        summary={
          <>
            Mova cada <Term id="classe">classe</Term> até a meta que você quer; abaixo de cada uma, a distância de hoje em{" "}
            <Term id="pp">p.p.</Term>
          </>
        }
        infoLabel="Como as metas guiam o aporte"
        info="Os aportes vão sempre para o que está mais longe da meta."
        actions={
          <div className="preset-row">
            <fieldset className="preset-row__group" aria-label="Perfis prontos">
              {PRESETS.map((preset) => (
                <button
                  key={preset.id}
                  type="button"
                  aria-pressed={sameTargets(preset.targets, draft)}
                  className={cx("preset-btn", sameTargets(preset.targets, draft) && "is-active")}
                  onClick={() => change(preset.targets)}
                >
                  {preset.label}
                </button>
              ))}
            </fieldset>
            <InfoTip label="O que cada perfil pronto faz" align="end" placement="bottom">
              <span className="preset-row__tip">
                {PRESETS.map((preset) => (
                  <span key={preset.id}>
                    <strong>{preset.label}:</strong> {preset.description}
                  </span>
                ))}
              </span>
            </InfoTip>
          </div>
        }
      />

      <Grid cols="main-aside" alignStart>
        <Panel title="Metas por classe">
          <Grid cols={2} className="goals__sliders">
            {ASSET_CLASSES.map((assetClass) => {
              const id = `goal-${assetClass}`;
              const nowId = `${id}-now`;
              const value = draft[assetClass];
              const now = current[assetClass] ?? 0;
              const gap = goalGap(now, value);
              return (
                <div key={assetClass} className="goal-row" style={{ ["--class-color" as string]: classColor(assetClass) }}>
                  <div className="goal-row__head">
                    <label htmlFor={id} className="goal-row__label">
                      <span className="dot" aria-hidden="true" />
                      {CLASS_META[assetClass].label}
                    </label>
                    <span className="goal-row__value">{formatPercent(value, 0)}</span>
                  </div>
                  {/* O traço fino no trilho é onde a classe está hoje: a distância até o
                      botão do controle (a meta) é o que a frase de baixo diz. Na meta, o
                      próprio botão marca o lugar e o traço sai (não corta o botão). */}
                  <div className="goal-row__track" style={{ ["--today" as string]: trackPosition(now) }}>
                    <input
                      id={id}
                      className="range range--class"
                      type="range"
                      min={0}
                      max={100}
                      step={1}
                      value={value}
                      aria-valuetext={formatPercent(value, 0)}
                      aria-describedby={nowId}
                      style={{ ["--fill" as string]: `${value}%` }}
                      onChange={(event) => change({ ...draft, [assetClass]: Number(event.target.value) })}
                    />
                    {gap !== 0 && <span className="goal-row__today" aria-hidden="true" />}
                  </div>
                  <p id={nowId} className="goal-row__now">
                    <span className="goal-row__now-mark" aria-hidden="true" />
                    hoje {formatPercent(now)} ·{" "}
                    <Delta
                      value={gap}
                      format={pointsMagnitude}
                      reference="da meta"
                      better="none"
                      equal="na meta"
                    />
                  </p>
                </div>
              );
            })}
          </Grid>
        </Panel>

        <div className="goals__side">
          <Panel as="aside" title="Resumo das metas" className="goals__summary">
            {/* O anel é a mensagem (a soma fecha 100%?): é ele que libera o Salvar,
                ao lado. Embaixo, à vista, a rosca: a composição das metas, outra
                forma de ver os controles. */}
            <div className="goals__figures">
              <SumRing sum={sum} />
              <div className="goals__actions">
                <MagneticButton disabled={!complete || !dirty} loading={save.isPending} onClick={submit}>
                  Salvar
                </MagneticButton>
                <MagneticButton variant="ghost" magnetic={false} disabled={sum === 0 || complete} onClick={() => change(balanceTargets(draft))}>
                  Equilibrar
                </MagneticButton>
                {dirty && (
                  <button
                    type="button"
                    className="link-btn"
                    onClick={() => {
                      setTouched(false);
                      setDraft(saved);
                    }}
                  >
                    Descartar mudanças
                  </button>
                )}
              </div>
            </div>
            {parts.title && (
              <section className="goals__composition" aria-label="Composição das metas">
                <p className="goals__composition-title">{parts.title}</p>
                {!parts.single && (
                  <div className="goals__composition-body">
                    <Donut
                      size={112}
                      thickness={12}
                      label={`Composição das metas: ${parts.title}.`}
                      segments={parts.rows.map((row) => ({
                        key: row.key,
                        value: row.value,
                        color: classColor(row.key),
                        label: row.label,
                      }))}
                    />
                    <ul className="goals__composition-list">
                      {parts.rows.map((row) => (
                        <li key={row.key} style={{ ["--class-color" as string]: classColor(row.key) }}>
                          <span className="dot" aria-hidden="true" />
                          <span className="goals__composition-name">{row.label}</span>
                          <span className="goals__composition-value">{formatPercent(row.value, 0)}</span>
                        </li>
                      ))}
                    </ul>
                  </div>
                )}
              </section>
            )}
          </Panel>

          <ConcentrationLimitCard />
        </div>
      </Grid>
    </Page>
  );
}
