import { useId } from "react";
import type { Objective } from "../../api/objectivesTypes";
import type { StrategyClassShare, StrategyParams } from "../../api/strategyTypes";
import { InfoTip } from "../../components/InfoTip";
import { Segmented, type SegmentedOption } from "../../components/Segmented";
import { listedName } from "../../lib/objectives";
import { useMoney } from "../../lib/privacy";
import { ClassShareChips, type ShareClass } from "../strategy/ClassShareChips";
import { COPY } from "../strategy/strategyCopy";
import type { PathChoice } from "./pathChoice";


type Kind = StrategyParams["kind"];

type StrategyPickerProps = {
  value: PathChoice;
  onChange: (next: PathChoice) => void;
  classes: readonly ShareClass[];
  /** Sem metas por classe, "Pela meta da carteira" fica desligado, com o motivo. */
  noTargets: boolean;
  /** Os objetivos em andamento; sem nenhum, o campo do objetivo some. */
  objectives: readonly Objective[];
  /** O caminho na tela é o guardado do objetivo escolhido (em Estratégias). */
  fromStrategies: boolean;
  /** O `id` da frase do problema das classes (o botão Calcular aponta para ela). */
  problemId: string;
};

/**
 * "Como este aporte entra?" (telas-f1 § 3.1), no painel do campo: o caminho é
 * parte do pedido. Duas opções na fase 1; "Direcionado" abre as classes com a
 * fatia e a meta escritas e, com duas ou mais, a parte de cada uma. Embaixo,
 * "Para qual objetivo?", que traz o caminho guardado em Estratégias.
 */
export function StrategyPicker({ value, onChange, classes, noTargets, objectives, fromStrategies, problemId }: Readonly<StrategyPickerProps>) {
  const money = useMoney();
  const labelId = useId();
  const selectId = useId();
  const options: readonly SegmentedOption<Kind>[] = [
    { id: "balanced", label: "Pela meta da carteira", disabled: noTargets },
    { id: "directed", label: "Direcionado" },
  ];
  const shares: StrategyClassShare[] = value.params.kind === "directed" ? value.params.classes : [];

  const setKind = (kind: Kind) =>
    onChange({ ...value, params: kind === "balanced" ? { kind: "balanced" } : { kind: "directed", classes: shares } });

  return (
    <div className="path-picker">
      <div className="path-picker__head">
        <span id={labelId} className="field__label">
          Como este aporte entra?
        </span>
        <InfoTip label="Como cada caminho divide o aporte" align="start">
          {COPY.picker.info}
        </InfoTip>
      </div>
      <Segmented<Kind> label="Como este aporte entra?" options={options} value={value.params.kind} onChange={setKind} className="path-picker__kinds" />
      {noTargets && <p className="path-picker__reason">{COPY.picker.noTargets}.</p>}
      {value.params.kind === "directed" && (
        <ClassShareChips
          legend="Para quais classes?"
          classes={classes}
          shares={shares}
          context="aportar"
          problemId={problemId}
          onChange={(next) => onChange({ ...value, params: { kind: "directed", classes: next } })}
        />
      )}
      {objectives.length > 0 && (
        <div className="path-picker__objective">
          <label htmlFor={selectId} className="field__label">
            Para qual objetivo?
          </label>
          <select
            id={selectId}
            className="text-input"
            value={value.objectiveId ?? ""}
            onChange={(event) => onChange({ ...value, objectiveId: event.target.value || null })}
          >
            <option value="">Nenhum</option>
            {objectives.map((o) => (
              <option key={o.id} value={o.id}>
                {listedName(o, objectives, money)}
              </option>
            ))}
          </select>
          {fromStrategies && value.objectiveId && (
            <p className="path-picker__from">
              {COPY.picker.fromStrategies}{" "}
              <a className="link-btn" href={`#/planejar/estrategias?objetivo=${encodeURIComponent(value.objectiveId)}`}>
                Ver
              </a>
            </p>
          )}
        </div>
      )}
    </div>
  );
}
