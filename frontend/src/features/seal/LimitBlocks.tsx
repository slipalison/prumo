import { useId, useState, type ReactNode } from "react";
import type { SealLimit } from "../../api/sealTypes";
import { InfoTip } from "../../components/InfoTip";
import { TermById } from "../../components/TermText";
import { StateMark } from "./SealIcons";
import { defaultChange, limitLabel, limitsSummary, pairChange, pairError, parseLimit, unmetRule, type LimitBlock, type LimitChange, type LimitPair } from "./sealLimits";
import { SealLineText } from "./SealLineText";
import { limitRow } from "./sealRowIds";
import { CRITERION_INFO, CRITERION_TERM, limitText, STATE_TEXT } from "./sealText";
import type { SealFlow } from "./useSealFlow";

type LimitBlockViewProps = {
  block: LimitBlock;
  flow: SealFlow;
  onChange: (row: string, change: LimitChange) => void;
};

/** O rascunho de um par: o que a pessoa digitou e ainda não gravou. Sem rascunho, o campo segue o servidor. */
type Draft = { met?: string; caution?: string; edited: "met" | "caution"; error: string };

const written = (limit: SealLimit) => limitText(limit.value, null);

/**
 * Os limites de um critério: três linhas com o ícone, a palavra e a regra. A
 * terceira é texto: sai das outras duas. Grava ao sair do campo e no Enter; o
 * par que ficou invertido espera o outro número e diz qual falta.
 */
export function LimitBlockView({ block, flow, onChange }: Readonly<LimitBlockViewProps>) {
  // Só existe rascunho enquanto ele não gravou: sem ele, o campo mostra o que o servidor tem.
  const [drafts, setDrafts] = useState<Record<string, Draft>>({});
  const row = limitRow(block.criterion);
  const reset = defaultChange([block]);
  const pending = Object.values(drafts).some((draft) => draft.error !== "");

  const commit = (pair: LimitPair, edited: "met" | "caution") => {
    const draft = drafts[pair.met.key];
    if (!draft) return;
    const parsed = parsePair(pair, draft, edited);
    if (parsed.error !== null) {
      setDrafts((current) => ({ ...current, [pair.met.key]: { ...draft, edited: parsed.role, error: parsed.error } }));
      return;
    }
    setDrafts((current) => without(current, pair.met.key));
    const change = pairChange(block, pair, parsed.met, parsed.caution);
    if (change) onChange(row, change);
  };

  const backToDefault = () => {
    setDrafts({});
    if (reset) onChange(row, reset);
  };

  const type = (pair: LimitPair, role: "met" | "caution", text: string) =>
    setDrafts((current) => ({ ...current, [pair.met.key]: { error: "", ...current[pair.met.key], [role]: text, edited: role } }));

  const field = (pair: LimitPair, role: "met" | "caution") => (
    <LimitField
      limit={pair[role]}
      text={drafts[pair.met.key]?.[role] ?? written(pair[role])}
      error={drafts[pair.met.key]?.edited === role ? (drafts[pair.met.key]?.error ?? "") : ""}
      onType={(text) => type(pair, role, text)}
      onCommit={() => commit(pair, role)}
    />
  );

  return (
    <li className="limit-block" data-criterion={block.criterion}>
      <div className="limit-block__head">
        <span className="limit-block__name">
          <TermById id={CRITERION_TERM[block.criterion]}>{block.name}</TermById>
          <InfoTip label={CRITERION_INFO[block.criterion].label}>{CRITERION_INFO[block.criterion].text}</InfoTip>
        </span>
        <span className="limit-block__default">Padrão: {limitsSummary(block, (limit) => limit.default)}</span>
      </div>
      {block.criterion === "profit" ? <ProfitLines block={block} field={field} /> : <PairLines pair={block.pairs[0]} field={field} />}
      <div className="limit-block__foot">
        <SealLineText line={flow.lines[row]} />
        {(reset || pending) && (
          <button type="button" className="link-btn seal-line__action" onClick={backToDefault}>
            Voltar ao padrão
          </button>
        )}
      </div>
    </li>
  );
}

type ParsedPair = { met: number; caution: number; error: null } | { error: string; role: "met" | "caution" };

/** Os dois números do par, ou o erro e o campo em que ele aparece: o próprio número antes, o do outro depois, a inversão por último. */
function parsePair(pair: LimitPair, draft: Draft, edited: "met" | "caution"): ParsedPair {
  const values = { met: parseLimit(pair.met, draft.met ?? written(pair.met)), caution: parseLimit(pair.caution, draft.caution ?? written(pair.caution)) };
  const other = edited === "met" ? "caution" : "met";
  for (const role of [edited, other] as const) {
    const { error } = values[role];
    if (error !== null) return { error, role };
  }
  const met = values.met.value ?? 0;
  const caution = values.caution.value ?? 0;
  const inverted = pairError(pair, met, caution, edited);
  return inverted ? { error: inverted, role: edited } : { met, caution, error: null };
}

function without(drafts: Record<string, Draft>, key: string): Record<string, Draft> {
  const next = { ...drafts };
  delete next[key];
  return next;
}

type Field = (pair: LimitPair, role: "met" | "caution") => ReactNode;

/** Uma linha de limite: o estado (ícone e palavra) e a regra ao lado. */
function LimitLine({ state, children }: Readonly<{ state: "met" | "caution" | "unmet"; children: ReactNode }>) {
  return (
    <li className="limit-line">
      <span className="limit-line__state">
        <StateMark state={state} size={16} />
        {STATE_TEXT[state]}
      </span>
      <span className="limit-line__rule">{children}</span>
    </li>
  );
}

const UNUSED = "não usada: os dois limites são iguais";

function PairLines({ pair, field }: Readonly<{ pair: LimitPair | undefined; field: Field }>) {
  if (!pair) return null;
  const lead = pair.met.bound === "max" ? "até" : "a partir de";
  const equal = pair.met.value === pair.caution.value;
  return (
    <ul className="limit-lines">
      <LimitLine state="met">
        {lead} {field(pair, "met")}
      </LimitLine>
      <LimitLine state="caution">
        {lead} {field(pair, "caution")}
        {equal && <span className="limit-line__note">{UNUSED}</span>}
      </LimitLine>
      <LimitLine state="unmet">{unmetRule(pair, pair.caution.value)}</LimitLine>
    </ul>
  );
}

/** O lucro junta duas contas na mesma frase: exercícios com lucro e anos em bolsa. */
function ProfitLines({ block, field }: Readonly<{ block: LimitBlock; field: Field }>) {
  const [profit, listed] = block.pairs;
  if (!profit || !listed) return null;
  const years = listed.caution.value;
  return (
    <ul className="limit-lines">
      <LimitLine state="met">
        lucro em {field(profit, "met")} dos 10 exercícios e {field(listed, "met")} anos ou mais em bolsa
      </LimitLine>
      <LimitLine state="caution">
        lucro em {field(profit, "caution")} dos 10 exercícios, ou {field(listed, "caution")} anos ou mais em bolsa e lucro em todos os exercícios que a CVM tem
      </LimitLine>
      <LimitLine state="unmet">
        menos que isso, ou menos de {limitText(years, null)} {years === 1 ? "ano" : "anos"} em bolsa
      </LimitLine>
    </ul>
  );
}

type LimitFieldProps = {
  limit: SealLimit;
  text: string;
  error: string;
  onType: (text: string) => void;
  onCommit: () => void;
};

const UNIT_MARK: Partial<Record<SealLimit["unit"], string>> = { multiple: "×", percent: "%" };

/** Um limite: o campo com a unidade colada e o erro logo embaixo, ligado a ele. */
function LimitField({ limit, text, error, onType, onCommit }: Readonly<LimitFieldProps>) {
  const errorId = useId();
  const unit = UNIT_MARK[limit.unit];
  return (
    <>
      <span className="rule-row__field">
        <input
          className="text-input rule-row__input limit-line__input"
          inputMode={limit.integer ? "numeric" : "decimal"}
          autoComplete="off"
          value={text}
          aria-label={limitLabel(limit)}
          aria-invalid={error ? true : undefined}
          aria-describedby={error ? errorId : undefined}
          onFocus={(event) => event.currentTarget.select()}
          onChange={(event) => onType(event.target.value)}
          onBlur={onCommit}
          onKeyDown={(event) => {
            if (event.key === "Enter") onCommit();
          }}
        />
        {unit && <span className="rule-row__unit">{unit}</span>}
      </span>
      {error && (
        <span id={errorId} className="rule-row__error limit-line__error" role="alert">
          {error}
        </span>
      )}
    </>
  );
}
