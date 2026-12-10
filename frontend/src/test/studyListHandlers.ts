import { http, HttpResponse } from "msw";
import type { StudyClass, StudyItem, StudyStatus } from "../api/studyListTypes";
import { progressOf } from "./answersFake";

/*
 * A lista de estudo dos EUA no banco falso (testes e demonstração): até 100
 * papéis por pessoa, com o estado da leitura, a régua e a renda por cota.
 * Tickers e números inventados.
 */

const LIMIT = 100;
const ADDED = "2026-12-01T12:00:00Z";
const COMPUTED = "2026-12-05T10:00:00Z";

const noMark = { percent: null, years: null, window: null, amount: null, yahoo: null, b3: null };

/** Um papel lido, com régua e renda (uma ação fictícia). */
export function studyItem(overrides: Partial<StudyItem> = {}): StudyItem {
  return {
    symbol: "XMPL",
    asset_class: "intl_stocks",
    kind: "stock",
    name: "Exemplo Corp",
    added_at: ADDED,
    status: "ready",
    in_portfolio: false,
    asset_id: null,
    needs_study: true,
    price: { price: 150, currency: "USD", price_brl: 825, as_of: COMPUTED },
    answers: { checklists: ["stocks"], rules: 9, yes: 6, no: 1, no_data: 2, computed_at: COMPUTED },
    income: {
      yield_percent: 0.47,
      yield_12m_percent: 0.52,
      unit_net: 3.85,
      recent_net: 4.29,
      windows: [6.13, 5.5, 5.5, 5.23, 5.15],
      years: 5,
      marks: [],
      computed_at: COMPUTED,
    },
    ...overrides,
  };
}

/** A lista de exemplo: um de cada estado (lido, em leitura, ETF com marcas, sem dado na SEC). */
export function sampleStudyItems(): StudyItem[] {
  return [
    studyItem(),
    studyItem({
      symbol: "XREIT",
      asset_class: "us_reits",
      kind: "reit",
      name: "Exemplo Imoveis Trust",
      status: "pending",
      price: { price: 54, currency: "USD", price_brl: 297, as_of: COMPUTED },
      answers: null,
      income: null,
    }),
    studyItem({
      symbol: "XETF",
      kind: "etf",
      name: "Exemplo Total Market ETF",
      price: { price: 280, currency: "USD", price_brl: 1540, as_of: COMPUTED },
      answers: { checklists: ["etf_core", "etf_broad"], rules: 7, yes: 4, no: 1, no_data: 2, computed_at: COMPUTED },
      income: {
        yield_percent: 1.02,
        yield_12m_percent: 0.71,
        unit_net: 15.71,
        recent_net: 10.93,
        windows: [15.62, 22.47, 23.1, null, null],
        years: 3,
        marks: [
          { ...noMark, code: "short_history", years: 3 },
          { ...noMark, code: "cut", percent: -31.4 },
        ],
        computed_at: COMPUTED,
      },
    }),
    studyItem({
      symbol: "XOFF",
      name: null,
      status: "no_sec_data",
      price: { price: 12.4, currency: "USD", price_brl: 68.2, as_of: COMPUTED },
      answers: null,
      income: null,
    }),
  ];
}

type State = { items: StudyItem[]; secDisabled: boolean; failing: boolean };

let state: State = { items: sampleStudyItems(), secDisabled: false, failing: false };

export function resetStudyList() {
  state = { items: sampleStudyItems(), secDisabled: false, failing: false };
}

export function setStudyItems(items: StudyItem[]) {
  state.items = items;
}

/** A lista cheia: 100 papéis fictícios. */
export function fillStudyList() {
  state.items = Array.from({ length: LIMIT }, (_, i) => studyItem({ symbol: `FIC${String(i).padStart(2, "0")}`, name: null }));
}

/** Sem `SEC_USER_AGENT` no servidor: todo papel fica fora da régua. */
export function disableStudySec() {
  state.secDisabled = true;
  state.items = state.items.map((item) => ({ ...item, status: "sec_disabled", answers: null }));
}

/** O papel na lista (a classe dele escolhe o questionário). */
export function studyEntry(symbol: string): StudyItem | undefined {
  return state.items.find((item) => item.symbol === symbol);
}

/** Responder um papel dos EUA fora da lista o põe nela (como o servidor). */
export function addStudyEntry(symbol: string, assetClass: StudyClass): void {
  if (!studyEntry(symbol)) state.items = [...state.items, newItem(symbol, assetClass)];
}

/** Tira o papel da lista (o Desfazer de um "pôr na lista" do assistente). */
export function removeStudyEntry(symbol: string): void {
  state.items = state.items.filter((item) => item.symbol !== symbol);
}

export function failStudyList(on: boolean) {
  state.failing = on;
}

/** Os estados de borda da demonstração (`#/mercado/seguidos?lista=vazia|cheia|sem-sec`). */
export function applyStudyScenario(name: string | null) {
  resetStudyList();
  if (name === "vazia") setStudyItems([]);
  if (name === "cheia") fillStudyList();
  if (name === "sem-sec") disableStudySec();
}

const problem = (status: number, code: string, detail: string) =>
  HttpResponse.json({ code, title: detail, detail, status }, { status, headers: { "Content-Type": "application/problem+json" } });

const US_SYMBOL = /^[A-Z][A-Z0-9.-]{0,9}$/;

function newItem(symbol: string, assetClass: StudyClass): StudyItem {
  const status: StudyStatus = state.secDisabled ? "sec_disabled" : "pending";
  return studyItem({
    symbol,
    asset_class: assetClass,
    kind: assetClass === "us_reits" ? "reit" : "stock",
    name: null,
    status,
    price: null,
    answers: null,
    income: null,
  });
}

export const studyListHandlers = [
  http.get("/api/v1/study-list", () => {
    if (state.failing) return problem(500, "internal", "falso fora do ar");
    const items = [...state.items]
      .sort((a, b) => a.symbol.localeCompare(b.symbol))
      .map((item) => ({ ...item, questionnaire: progressOf("us", item.symbol, item.asset_class, item.in_portfolio) }));
    return HttpResponse.json({ limit: LIMIT, count: items.length, sec_disabled: state.secDisabled, items });
  }),
  http.post("/api/v1/study-list", async ({ request }) => {
    const body = (await request.json()) as { symbol: string; asset_class: string };
    const symbol = body.symbol.trim().toUpperCase();
    if (!US_SYMBOL.test(symbol)) return problem(422, "validation_failed", "Simbolo dos EUA invalido.");
    if (body.asset_class !== "intl_stocks" && body.asset_class !== "us_reits") {
      return problem(422, "validation_failed", "A lista de estudo aceita Acoes Internacionais ou REITs.");
    }
    const assetClass: StudyClass = body.asset_class;
    const present = state.items.find((item) => item.symbol === symbol);
    if (present) {
      state.items = state.items.map((item) => (item.symbol === symbol ? { ...item, asset_class: assetClass } : item));
      return HttpResponse.json({ symbol, asset_class: assetClass, created: false }, { status: 200 });
    }
    if (state.items.length >= LIMIT) return problem(422, "study_list_full", "A lista de estudo tem o limite de 100 papeis.");
    state.items = [...state.items, newItem(symbol, assetClass)];
    return HttpResponse.json({ symbol, asset_class: assetClass, created: true }, { status: 201 });
  }),
  http.delete("/api/v1/study-list/:symbol", ({ params }) => {
    const symbol = String(params.symbol).toUpperCase();
    const before = state.items.length;
    state.items = state.items.filter((item) => item.symbol !== symbol);
    return state.items.length === before ? problem(404, "not_found", "nao encontrado") : new HttpResponse(null, { status: 204 });
  }),
];
