import { useId } from "react";
import type { AssetClass } from "../../api/types";
import type { Objective } from "../../api/objectivesTypes";
import type { StrategyClassShare, StrategyParams } from "../../api/strategyTypes";
import { InfoTip } from "../../components/InfoTip";
import { Segmented, type SegmentedOption } from "../../components/Segmented";
import { listedName } from "../../lib/objectives";
import { useMoney } from "../../lib/privacy";
import { ClassShareChips, type ShareClass } from "../strategy/ClassShareChips";
import { COPY } from "../strategy/strategyCopy";
import { BASKET_CLASSES } from "../strategy/basketStory";
import { BASKET_NAME } from "../strategy/strategyStory";
import { BasketClasses } from "./BasketClasses";
import type { PathHeadlineSource } from "./headline";
import { PathHeadline } from "./PathHeadline";
import type { PathChoice } from "./pathChoice";
import { paramsFor } from "./pathChoice";


type Kind = StrategyParams["kind"];

const NO_OBJECTIVE_HINT = "Escolha um objetivo para ver quanto este caminho pede e quando chega.";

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
  /** Valor e Tempo do caminho na tela, pelo quadro de Estratégias; sem ele, a linha não aparece. */
  headline?: PathHeadlineSource | null;
  /** No objetivo de renda, as classes que não pagam proventos (o chip diz isso, como em Estratégias). */
  notPaying?: readonly AssetClass[];
};

/**
 * "Para qual objetivo?" e "Como este aporte entra?" (telas-f1 § 3.1), no painel
 * do campo: o caminho é parte do pedido. O objetivo vem primeiro porque traz o
 * caminho guardado em Estratégias: escolhido depois, ele trocaria o caminho que
 * a pessoa acabou de marcar (frente C, 2026-12-09). "Direcionado" abre as
 * classes com a fatia e a meta escritas e, com duas ou mais, a parte de cada
 * uma. Embaixo do caminho, o Valor e o Tempo dele para o objetivo.
 */
export function StrategyPicker({ value, onChange, classes, noTargets, objectives, fromStrategies, problemId, headline, notPaying = [] }: Readonly<StrategyPickerProps>) {
  const money = useMoney();
  const labelId = useId();
  const selectId = useId();
  const measured = classes.filter((c) => BASKET_CLASSES.includes(c.asset_class));
  const unmeasured = classes.filter((c) => !BASKET_CLASSES.includes(c.asset_class));
  const options: readonly SegmentedOption<Kind>[] = [
    { id: "balanced", label: "Pela meta da carteira", disabled: noTargets },
    { id: "directed", label: "Direcionado" },
    { id: "basket", label: BASKET_NAME, disabled: measured.length === 0 },
  ];
  const shares: StrategyClassShare[] = value.params.kind === "balanced" ? [] : value.params.classes;
  const chosen = objectives.find((o) => o.id === value.objectiveId) ?? null;

  const setKind = (kind: Kind) => onChange({ ...value, params: paramsFor(kind, shares, measured) });

  return (
    <div className="path-picker">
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
        </div>
      )}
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
      {value.params.kind === "basket" && (
        <BasketClasses
          classes={measured}
          unmeasured={unmeasured}
          shares={shares}
          objectiveId={value.objectiveId}
          problemId={problemId}
          onChange={(next) => onChange({ ...value, params: { kind: "basket", classes: next } })}
        />
      )}
      {value.params.kind === "directed" && (
        <ClassShareChips
          legend="Para quais classes?"
          classes={classes}
          shares={shares}
          context="aportar"
          problemId={problemId}
          notPaying={notPaying}
          onChange={(next) => onChange({ ...value, params: { kind: "directed", classes: next } })}
        />
      )}
      <PathHeadline headline={headline} objective={chosen} />
      {/* Sem objetivo, o lugar do Valor e Tempo diz por que está vazio (revisão do designer, P8). */}
      {objectives.length > 0 && !chosen && <p className="path-picker__reason">{NO_OBJECTIVE_HINT}</p>}
      {fromStrategies && value.objectiveId && (
        <p className="path-picker__from">
          {COPY.picker.fromStrategies}{" "}
          <a className="link-btn" href={`#/planejar/estrategias?objetivo=${encodeURIComponent(value.objectiveId)}`}>
            Ver
          </a>
        </p>
      )}
    </div>
  );
}
