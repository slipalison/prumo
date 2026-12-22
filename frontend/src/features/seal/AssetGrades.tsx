import { useMemo, useState } from "react";
import { useSeal } from "../../api/sealQueries";
import type { Seal, SealGrade, SealSettings } from "../../api/sealTypes";
import { AssetIcon } from "../../components/AssetIcon";
import { Panel } from "../../components/Layout";
import { Skeleton } from "../../components/Skeleton";
import { SymbolCombobox } from "../portfolio/SymbolCombobox";
import { GradeQuestionsTip } from "./GradeGuide";
import { GradePicker } from "./GradePicker";
import { effectiveGrade, gradeAt, gradeIndex, inheritedGrade, inheritedText, rowId, scopesOf, type GradeIndex, type ScopeGrade } from "./sealGrades";
import { SealLineText } from "./SealLineText";
import { sealHref } from "./sealLinks";
import { segmentOf, segmentPath } from "./sealStory";
import { GRADE_QUESTIONS_TITLE, GRADE_TEXT, noneText } from "./sealText";
import type { SealFlow } from "./useSealFlow";

export const ASSET_GRADES_ID = "nota-de-um-ativo";

type AssetGradesProps = {
  settings: SealSettings;
  seals: Readonly<Record<string, Seal>>;
  /** Empresas da pessoa que a B3 não classifica: a nota delas só existe aqui. */
  unclassified: readonly string[];
  flow: SealFlow;
  onGrade: (symbol: string, grade: SealGrade | null) => void;
};

/**
 * As notas que valem para um ativo só. A busca abre a linha do ativo no topo;
 * as que existem ficam embaixo, de A a Z. A linha que perde a nota continua
 * na tela até sair da página: é nela que está o Desfazer.
 */
export function AssetGrades({ settings, seals, unclassified, flow, onGrade }: Readonly<AssetGradesProps>) {
  const [text, setText] = useState("");
  const [picked, setPicked] = useState<string[]>([]);
  const [seen, setSeen] = useState<string[]>([]);
  const index = useMemo(() => gradeIndex(settings.grades), [settings.grades]);
  const rows = useMemo(() => {
    const graded = settings.grades.filter((g) => g.scope === "asset").map((g) => g.key);
    const rest = new Set([...graded, ...unclassified, ...seen].filter((symbol) => !picked.includes(symbol)));
    return [...picked, ...[...rest].sort((a, b) => a.localeCompare(b))];
  }, [settings.grades, unclassified, seen, picked]);

  const grade = (symbol: string, value: SealGrade | null) => {
    setSeen((current) => (current.includes(symbol) ? current : [...current, symbol]));
    onGrade(symbol, value);
  };

  return (
    <Panel
      id={ASSET_GRADES_ID}
      tabIndex={-1}
      title="Nota só para um ativo"
      infoLabel={GRADE_QUESTIONS_TITLE}
      info={<GradeQuestionsTip />}
      subtitle="Quando um ativo foge do segmento dele, dê a nota só para ele. Ela vale no lugar das outras."
    >
      <div className="asset-grades__search">
        <SymbolCombobox
          id="seal-asset-search"
          label="Ativo da B3"
          placeholder="AAAA4, CCCC11…"
          value={text}
          onChange={setText}
          onSelect={(suggestion) => {
            setText("");
            const symbol = suggestion.symbol.toUpperCase();
            setPicked((current) => [symbol, ...current.filter((s) => s !== symbol)]);
          }}
        />
      </div>
      {rows.length > 0 && (
        <ul className="grade-rows asset-grades__list" aria-label="Notas só para um ativo">
          {rows.map((symbol) => (
            <AssetGradeRow key={symbol} symbol={symbol} known={seals[symbol]} index={index} flow={flow} onGrade={grade} />
          ))}
        </ul>
      )}
    </Panel>
  );
}

type AssetGradeRowProps = {
  symbol: string;
  /** O selo, quando a tela já o leu com os outros; o ativo da busca é lido aqui. */
  known: Seal | undefined;
  index: GradeIndex;
  flow: SealFlow;
  onGrade: (symbol: string, grade: SealGrade | null) => void;
};

/** "hoje: Estável, pelo setor": a nota que vale antes de a pessoa dar a do ativo. */
function todayText(valid: ScopeGrade | null): string {
  if (!valid) return "hoje: sem nota";
  const origin = { sector: "pelo setor", segment: "pelo segmento", fund_segment: "pelo segmento", asset: "só para ele" }[valid.scope];
  return `hoje: ${GRADE_TEXT[valid.grade]}, ${origin}`;
}

function AssetGradeRow({ symbol, known, index, flow, onGrade }: Readonly<AssetGradeRowProps>) {
  const own = useSeal(symbol, known === undefined);
  const seal = known ?? own.data;
  const criterion = seal && segmentOf(seal);
  if (!seal) {
    return (
      <li className="grade-row grade-row__main grade-row__main--single">
        {own.isError ? <p className="grade-row__detail">Não consegui ler o selo de {symbol} agora.</p> : <Skeleton height={64} />}
      </li>
    );
  }
  if (!criterion) {
    return (
      <li className="grade-row grade-row__main grade-row__main--single">
        <p className="grade-row__detail">
          {symbol} não tem selo: {noneText(seal.reason).short}.
        </p>
      </li>
    );
  }
  const options = scopesOf(symbol, criterion, seal.kind);
  const value = gradeAt(index, "asset", symbol);
  const above = inheritedGrade(options, "asset", index);
  const inherited = !value && above ? { grade: above.grade, text: inheritedText(above) } : null;
  return (
    <li className="grade-row">
      <div className="grade-row__main grade-row__main--single">
        <p className="grade-row__name grade-row__name--asset">
          <AssetIcon symbol={symbol} assetClass={seal.kind === "fund" ? "br_reits" : "br_stocks"} size="sm" />
          <a href={sealHref(symbol)} className="grade-row__symbol">
            {symbol}
          </a>
        </p>
        <p className="grade-row__detail">
          {segmentPath(criterion).join(" › ")} · {todayText(effectiveGrade(options, index))}
        </p>
        <div className="grade-row__picker">
          <GradePicker name={`só ${symbol}`} value={value} inherited={inherited} onChange={(grade) => onGrade(symbol, grade)} />
          <SealLineText line={flow.lines[rowId("asset", symbol)]}>
            {value && options.length > 1 && (
              <button type="button" className="link-btn seal-line__action" onClick={() => onGrade(symbol, null)}>
                Usar a do segmento
              </button>
            )}
            {inherited && (
              <span className="seal-line__part" aria-hidden="true">
                {inherited.text}
              </span>
            )}
          </SealLineText>
        </div>
      </div>
    </li>
  );
}
