import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { sealKeys } from "../../api/sealQueries";
import type { Seal, SealCriterion, SealGrade, SealScope, SealSettings } from "../../api/sealTypes";
import { Segmented } from "../../components/Segmented";
import { ViewSwapProvider } from "../../components/viewSwap";
import { GradePicker } from "./GradePicker";
import { effectiveGrade, gradeAt, gradeIndex, gradeStep, inheritedGrade, inheritedText, rowId, scopeName, scopeReach, scopesOf, winnerText, winningOver, type ScopeOption } from "./sealGrades";
import { SealLineText } from "./SealLineText";
import { savedAnnouncement } from "./sealStory";
import type { SealFlow } from "./useSealFlow";

type GradeFieldProps = {
  symbol: string;
  seal: Seal;
  criterion: SealCriterion;
  settings: SealSettings;
  flow: SealFlow;
  /** A âncora das pílulas. */
  pickerId: string;
};

/** O nome do grupo de pílulas pelo escopo: "Financeiro", "Bancos", "só AAAA4". */
const pickerName = ({ scope, key }: ScopeOption) => (scope === "asset" ? `só ${key}` : scopeName(scope, key));

/**
 * A nota de segmento dentro da seção do ativo: para onde ela vale (o setor
 * inteiro, o segmento ou só este ativo), a consequência escrita e as três
 * pílulas. Trocar para onde vale não grava nada; tocar na pílula grava.
 */
export function GradeField({ symbol, seal, criterion, settings, flow, pickerId }: Readonly<GradeFieldProps>) {
  const client = useQueryClient();
  const [chosen, setChosen] = useState<SealScope | null>(null);
  const index = gradeIndex(settings.grades);
  const options = scopesOf(symbol, criterion, seal.kind);
  // Sem escolha, abre no escopo da nota que vale; sem nota, no mais amplo: é o que completa mais selos de uma vez.
  const wanted = chosen ?? effectiveGrade(options, index)?.scope ?? options[0]?.scope;
  const option = options.find((o) => o.scope === wanted) ?? options[0];
  if (!option) return null;

  const { scope, key } = option;
  const row = rowId(scope, key);
  const inherited = inheritedGrade(options, scope, index);
  const own = gradeAt(index, scope, key);
  const winner = winningOver(options, scope, index);

  const save = (target: Pick<ScopeOption, "scope" | "key">, grade: SealGrade | null) => {
    // A nota nova muda qual escopo vale: a escolha da pessoa fica onde estava.
    setChosen(scope);
    const step = gradeStep(index, target.scope, target.key, grade);
    flow.save({
      row,
      patch: { grades: [step.patch] },
      undo: { grades: [step.undo] },
      before: step.before,
      announce: (undone) => savedAnnouncement(symbol, client.getQueryData<Seal>(sealKeys.one(symbol)), undone),
    });
  };

  return (
    <div className="grade-field">
      {options.length > 1 && (
        <div className="grade-field__scope">
          <span className="grade-field__label" aria-hidden="true">
            Dar a nota para
          </span>
          {/* Escolher para onde a nota vale não troca a visão do painel: o corpo não reentra. */}
          <ViewSwapProvider value={null}>
            <Segmented
              label="Dar a nota para"
              className="grade-field__segmented"
              options={options.map((o) => ({ id: o.scope, label: o.label }))}
              value={scope}
              onChange={setChosen}
            />
          </ViewSwapProvider>
        </div>
      )}
      <p className="grade-field__reach">
        {options.length > 1 ? scopeReach(settings, option) : `A B3 não classifica esta empresa. A nota vale só para ${symbol}.`}
      </p>
      <GradePicker
        id={pickerId}
        name={pickerName(option)}
        value={own}
        inherited={!own && inherited ? { grade: inherited.grade, text: inheritedText(inherited) } : null}
        onChange={(grade) => save(option, grade)}
      />
      <SealLineText line={flow.lines[row]}>
        {!own && inherited && (
          <span className="seal-line__part" aria-hidden="true">
            {inheritedText(inherited)}
          </span>
        )}
      </SealLineText>
      {winner && (
        <p className="grade-field__winner">
          {winnerText(winner)}{" "}
          <button type="button" className="link-btn seal-line__action" onClick={() => save(winner, null)}>
            Tirar essa nota
          </button>
        </p>
      )}
    </div>
  );
}
