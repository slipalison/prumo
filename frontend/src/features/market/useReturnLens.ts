import { useEffect, useState } from "react";
import { ApiError } from "../../api/client";
import type { Criteria, ReturnPeriod, SavedScreen, ScreenPage, Universe } from "../../api/marketTypes";
import type { SymbolSuggestion } from "../../api/types";
import { readViewChoice, saveViewChoice } from "../../lib/viewChoice";
import {
  addReference,
  DEFAULT_PERIOD,
  DEFAULT_REFERENCE,
  failureNotice,
  forgetReferences,
  LENS_REFUSALS,
  periodOf,
  periodStatus,
  PERIOD_VIEW,
  PERIODS,
  readReferences,
  referenceCriteria,
  referencesOf,
  referencesStatus,
  saveReferences,
  toggleReference,
  type FailureOrigin,
  type ReferenceChange,
} from "./returnsText";

/**
 * A lente do retorno no período: o período e as referências da comparação.
 * Não são critérios (não tiram linha nenhuma): ficam fora do `Choice`, vão no
 * pedido como a ordem vai, e só ficam lembrados quando a tabela deles chega.
 * A regra do erro é a da ordem: a tabela anterior fica, o controle volta ao
 * que ela mostra, e uma frase diz por quê.
 */
export type Lens = { universe: Universe; period: ReturnPeriod; refs: readonly string[] };

/** De onde veio a escolha pendente: cada uma pede a sua frase se falhar. */
type Origin =
  | { kind: "start" }
  | { kind: "references" }
  | { kind: "period"; from: ReturnPeriod }
  | { kind: "saved"; name: string }
  | { kind: "fallback" };

type LensState = {
  wanted: Lens;
  origin: Origin;
  /** A lente da tabela na tela; `null` antes da primeira chegar. */
  shown: Lens | null;
  /** A frase do grupo: o limite, o mínimo, a busca que não vale, a recusa do servidor. */
  notice: string | null;
  /** O que a região de status diz quando a tabela nova chega (nunca ao abrir a tela). */
  status: string;
};

function defaultRefs(universe: Universe): string[] {
  return [DEFAULT_REFERENCE[universe]];
}

function rememberedLens(universe: Universe, period: ReturnPeriod): Lens {
  return { universe, period, refs: readReferences(universe) ?? defaultRefs(universe) };
}

function sameRefs(a: readonly string[], b: readonly string[]): boolean {
  return a.length === b.length && a.every((code, index) => code === b[index]);
}

export function sameLens(a: Lens | null, b: Lens | null): boolean {
  if (!a || !b) return a === b;
  return a.universe === b.universe && a.period === b.period && sameRefs(a.refs, b.refs);
}

/** O que vai no pedido: `period` sempre; `benchmark` ou `beat` só fora da padrão sozinha. */
export function lensCriteria(lens: Lens): Pick<Criteria, "period" | "benchmark" | "beat"> {
  return { period: lens.period, ...referenceCriteria(lens.universe, lens.refs) };
}

/** A recusa de uma escolha pendente da lente: volta ao que a tabela mostra, com a frase (`LENS_REFUSALS`). */
export function isLensRefusal(error: unknown): error is ApiError {
  return error instanceof ApiError && (LENS_REFUSALS as readonly string[]).includes(error.code);
}

type Fallback = { lens: Lens; notice: string | null };

/** Para onde a escolha recusada volta, e a frase que explica. */
function fallbackOf(state: LensState, error: ApiError): Fallback | null {
  const { wanted, origin, shown } = state;
  const failure = { code: error.code, ...error.extensions };
  const onScreen = shown?.universe === wanted.universe ? shown : null;
  const toDefault: Lens = { ...wanted, refs: defaultRefs(wanted.universe) };
  let lens: Lens;
  let from: FailureOrigin | null = null;
  switch (origin.kind) {
    case "references":
      lens = onScreen ?? toDefault;
      from = { kind: "references", shown: lens.refs };
      break;
    case "period":
      lens = onScreen ?? { ...wanted, period: origin.from };
      from = { kind: "period", from: origin.from };
      break;
    case "saved": {
      const before = onScreen?.refs ?? readReferences(wanted.universe) ?? defaultRefs(wanted.universe);
      lens = { ...wanted, refs: sameRefs(before, wanted.refs) ? defaultRefs(wanted.universe) : before };
      from = { kind: "saved", name: origin.name, fallback: lens.refs };
      break;
    }
    case "start":
      forgetReferences(wanted.universe);
      lens = toDefault;
      from = { kind: "remembered", fallback: DEFAULT_REFERENCE[wanted.universe] };
      break;
    case "fallback":
      lens = toDefault;
      break;
  }
  if (sameLens(lens, wanted)) return null;
  return { lens, notice: from ? failureNotice(failure, wanted.period, from) : state.notice };
}

/** O que a região de status diz da tabela que chegou, pela escolha que a trouxe. */
function statusOf(origin: Origin, data: ScreenPage): string {
  if (origin.kind === "period") return periodStatus(data.period);
  if (origin.kind === "references") return referencesStatus(data.benchmarks);
  if (origin.kind === "saved") return [periodStatus(data.period), referencesStatus(data.benchmarks)].filter(Boolean).join(" ");
  return "";
}

export type ReturnLens = {
  /** A escolha de agora (os controles e o pedido). */
  lens: Lens;
  /** A escolha da tabela na tela; `null` antes da primeira chegar. */
  shown: Lens | null;
  /** A escolha nova ainda não chegou: a tabela e a janela ficam um tom abaixo. */
  pending: boolean;
  notice: string | null;
  status: string;
  setPeriod: (period: ReturnPeriod) => void;
  /** Tocar numa ficha fixa (entra ou sai). */
  toggle: (code: string) => void;
  /** Tirar a ficha de um papel; devolve se saiu (a única referência não sai). */
  remove: (code: string) => boolean;
  /** Um papel escolhido na busca; devolve se entrou. */
  add: (suggestion: SymbolSuggestion) => boolean;
  backToDefault: () => void;
  applySaved: (saved: SavedScreen) => void;
  /** A tabela da escolha pendente chegou: ela passa a ser a lembrada. */
  arrive: (data: ScreenPage) => void;
  /** O pedido falhou: com recusa de referência, volta e explica; outro erro fica com a tela. */
  fail: (error: unknown) => void;
};

/**
 * O período (uma escolha só, para as duas tabelas) e as referências (por
 * tabela) do Rastreador. Trocar de tabela traz as referências lembradas da
 * outra; o período fica.
 */
export function useReturnLens(universe: Universe): ReturnLens {
  const [state, setState] = useState<LensState>(() => ({
    wanted: rememberedLens(universe, readViewChoice(PERIOD_VIEW, PERIODS) ?? DEFAULT_PERIOD),
    origin: { kind: "start" },
    shown: null,
    notice: null,
    status: "",
  }));
  // Ações ↔ FIIs: as referências passam a ser as da outra tabela (a escolha de agora acompanha a tabela).
  if (state.wanted.universe !== universe) {
    setState({ ...state, wanted: rememberedLens(universe, state.wanted.period), origin: { kind: "start" }, notice: null });
  }
  const { wanted } = state;
  const choose = (next: Lens, origin: Origin) => setState((current) => ({ ...current, wanted: next, origin, notice: null }));
  const say = (notice: string) => setState((current) => ({ ...current, notice }));
  const applyChange = (change: ReferenceChange): boolean => {
    if (change.notice !== undefined) {
      say(change.notice);
      return false;
    }
    choose({ ...wanted, refs: change.refs }, { kind: "references" });
    return true;
  };
  return {
    lens: wanted,
    shown: state.shown,
    pending: !sameLens(state.shown, wanted),
    notice: state.notice,
    status: state.status,
    setPeriod: (period) => {
      if (period !== wanted.period) choose({ ...wanted, period }, { kind: "period", from: wanted.period });
    },
    toggle: (code) => {
      applyChange(toggleReference(wanted.refs, code));
    },
    remove: (code) => applyChange(toggleReference(wanted.refs, code)),
    add: (suggestion) => applyChange(addReference(wanted.refs, suggestion)),
    backToDefault: () => choose({ ...wanted, refs: defaultRefs(wanted.universe) }, { kind: "references" }),
    applySaved: (saved) => {
      const target = saved.criteria.universe;
      choose({ universe: target, period: periodOf(saved.criteria), refs: referencesOf(target, saved.criteria) }, { kind: "saved", name: saved.name });
    },
    arrive: (data) => {
      if (sameLens(state.shown, wanted)) return;
      saveViewChoice(PERIOD_VIEW, wanted.period);
      saveReferences(wanted.universe, wanted.refs);
      setState({ ...state, shown: wanted, status: statusOf(state.origin, data) });
    },
    fail: (error) => {
      if (!isLensRefusal(error) || sameLens(state.shown, wanted)) return;
      const fallback = fallbackOf(state, error);
      if (fallback) setState({ ...state, wanted: fallback.lens, origin: { kind: "fallback" }, notice: fallback.notice });
    },
  };
}

type LensQuery = { isSuccess: boolean; isPlaceholderData: boolean; isError: boolean; error: unknown; data: ScreenPage | undefined };

/**
 * Liga a lente à consulta da tabela: a cada desenho, só age com uma escolha
 * pendente, e a chegada (ou a recusa) a resolve de uma vez. Como a
 * `useServerSort` faz com a ordem.
 */
export function useLensSettle(control: ReturnLens, query: LensQuery): void {
  useEffect(() => {
    if (!control.pending) return;
    if (query.isError) control.fail(query.error);
    else if (query.isSuccess && !query.isPlaceholderData && query.data) control.arrive(query.data);
  });
}
