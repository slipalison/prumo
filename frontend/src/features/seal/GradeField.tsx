import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { sealKeys } from "../../api/sealQueries";
import type { Seal, SealCriterion, SealGrade, SealScope, SealSettings } from "../../api/sealTypes";
import { Segmented } from "../../components/Segmented";
import { ViewSwapProvider } from "../../components/viewSwap";
import { GradeControl } from "./GradeControl";
import {
  backText,
  beforeText,
  effectiveGrade,
  gradeAt,
  gradeIndex,
  gradeStep,
  inheritedGrade,
  inheritedText,
  personGrade,
  rowId,
  scopeName,
  scopeReach,
  scopesOf,
  sectorCountsText,
  stillText,
  winnerText,
  winningOver,
  type GradeIndex,
  type ScopeOption,
} from "./sealGrades";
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

/** Sem escolha de quem lê, abre onde está a nota da pessoa que vale; sem nenhuma, só no ativo (na ação) ou no segmento (no FII). */
function openingScope(options: readonly ScopeOption[], index: GradeIndex, seal: Seal): SealScope | undefined {
  return personGrade(options, index)?.scope ?? (seal.kind === "fund" ? options[0] : options.at(-1))?.scope;
}

/**
 * A nota da pessoa dentro da seção do ativo: para onde ela vale (o setor
 * inteiro, o segmento ou só este ativo), a consequência escrita, as três pílulas
 * e o caminho de volta. Trocar para onde vale não grava nada; tocar na pílula
 * grava.
 */
export function GradeField({ symbol, seal, criterion, settings, flow, pickerId }: Readonly<GradeFieldProps>) {
  const client = useQueryClient();
  const [chosen, setChosen] = useState<SealScope | null>(null);
  const index = gradeIndex(settings.grades);
  const options = scopesOf(symbol, criterion, seal.kind);
  const wanted = chosen ?? openingScope(options, index, seal);
  const option = options.find((o) => o.scope === wanted) ?? options[0];
  if (!option) return null;

  const { scope, key } = option;
  const { calculated } = criterion;
  const row = rowId(scope, key);
  const inherited = inheritedGrade(options, scope, index, calculated);
  const own = gradeAt(index, scope, key);
  const winner = winningOver(options, scope, index);
  const isCalculated = Boolean(calculated);

  const save = (target: Pick<ScopeOption, "scope" | "key">, grade: SealGrade | null) => {
    // A nota nova muda qual escopo vale: a escolha da pessoa fica onde estava.
    setChosen(scope);
    const rest = beforeText(inheritedGrade(options, target.scope, index, calculated), target.scope, isCalculated);
    const step = gradeStep(index, target.scope, target.key, grade, rest);
    flow.save({
      row,
      patch: { grades: [step.patch] },
      undo: { grades: [step.undo] },
      before: step.before,
      kept: stillText(effectiveGrade(options, index, calculated)),
      announce: (undone) => savedAnnouncement(symbol, client.getQueryData<Seal>(sealKeys.one(symbol)), { undone, cleared: grade === null }),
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
      <p className="grade-field__reach">{scopeReach(settings, option, isCalculated)}</p>
      <GradeControl
        id={pickerId}
        name={scopeName(scope, key)}
        own={own}
        inherited={inherited ? { grade: inherited.grade, text: inheritedText(inherited, option) } : null}
        rest={scope === "sector" ? sectorCountsText(settings, key) : ""}
        back={backText(inherited, scope, isCalculated)}
        line={flow.lines[row]}
        onChange={(grade) => save(option, grade)}
      />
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
