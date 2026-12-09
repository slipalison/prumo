import { useState } from "react";
import type { RulerFilter } from "../../api/basketTypes";
import { useViewChoice } from "../../lib/viewChoice";
import { defaultFilter } from "./rulerStory";

/*
 * Os filtros da régua na página Cesta. Respostas, proventos, carteira e ordem
 * ficam lembrados neste navegador (`useViewChoice`, como as visões); a busca,
 * o motivo e a página são do momento. Trocar qualquer filtro volta à primeira
 * página. Proventos tem uma escolha para o objetivo de renda (ligado por
 * padrão) e outra para os demais (desligado por padrão): ligar num não liga no
 * outro (decisão do dono 3).
 */

const ANSWERS = ["sem-nao", "todas"] as const;
const PAYERS = ["pagam", "todos"] as const;
const HOLDINGS = ["todos", "na", "fora"] as const;
const ORDERS = ["rule", "ticker"] as const;

type Holding = (typeof HOLDINGS)[number];

const HOLDING_OF: Record<Holding, RulerFilter["holding"]> = { todos: "all", na: "in", fora: "out" };
const HOLDING_KEY: Record<RulerFilter["holding"], Holding> = { all: "todos", in: "na", out: "fora" };

export type RulerFilterState = {
  filter: RulerFilter;
  page: number;
  /** Os chips e a ordem estão no padrão (sem busca nem motivo). */
  isDefault: boolean;
  setAnswers: (on: boolean) => void;
  setPayer: (on: boolean) => void;
  setHolding: (holding: RulerFilter["holding"]) => void;
  setOrder: (order: RulerFilter["order"]) => void;
  setReason: (reason: string | null) => void;
  setQuery: (q: string) => void;
  setPage: (page: number) => void;
  /** "Ver todos": desliga respostas, proventos e carteira de uma vez, e tira busca e motivo. */
  showAll: () => void;
  /** "Voltar ao padrão": sem nenhum Não e, na renda, pagam proventos. */
  reset: () => void;
  /** Tira a busca e o motivo (a linha de status de quem buscou ou tocou num motivo). */
  clear: () => void;
};

export function useRulerFilter(income: boolean): RulerFilterState {
  const fallback = defaultFilter(income);
  const [answers, chooseAnswers] = useViewChoice("cesta.respostas", ANSWERS, "sem-nao");
  const [payer, choosePayer] = useViewChoice(income ? "cesta.proventos.renda" : "cesta.proventos", PAYERS, income ? "pagam" : "todos");
  const [holding, chooseHolding] = useViewChoice("cesta.carteira", HOLDINGS, "todos");
  const [order, chooseOrder] = useViewChoice("estrategias.cesta", ORDERS, "rule");
  const [reason, setReasonNow] = useState<string | null>(null);
  const [q, setQ] = useState("");
  const [page, setPage] = useState(1);

  const filter: RulerFilter = {
    answers: answers === "sem-nao" ? "without_no" : "all",
    payer: payer === "pagam" ? "paying" : "all",
    holding: HOLDING_OF[holding],
    status: "all",
    reason,
    q,
    order: order === "ticker" ? "symbol" : "rule",
  };
  const isDefault = filter.answers === fallback.answers && filter.payer === fallback.payer && filter.holding === fallback.holding;
  const first = <T>(apply: (value: T) => void) => (value: T) => {
    apply(value);
    setPage(1);
  };

  return {
    filter,
    page,
    isDefault,
    setAnswers: first((on: boolean) => chooseAnswers(on ? "sem-nao" : "todas")),
    setPayer: first((on: boolean) => choosePayer(on ? "pagam" : "todos")),
    setHolding: first((value: RulerFilter["holding"]) => chooseHolding(HOLDING_KEY[value])),
    setOrder: first((value: RulerFilter["order"]) => chooseOrder(value === "symbol" ? "ticker" : "rule")),
    setReason: first(setReasonNow),
    setQuery: first(setQ),
    setPage,
    showAll: () => {
      chooseAnswers("todas");
      choosePayer("todos");
      chooseHolding("todos");
      setReasonNow(null);
      setQ("");
      setPage(1);
    },
    reset: () => {
      chooseAnswers("sem-nao");
      choosePayer(fallback.payer === "paying" ? "pagam" : "todos");
      chooseHolding("todos");
      setReasonNow(null);
      setQ("");
      setPage(1);
    },
    clear: () => {
      setReasonNow(null);
      setQ("");
      setPage(1);
    },
  };
}
