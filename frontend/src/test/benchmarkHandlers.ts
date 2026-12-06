import { http, HttpResponse, type HttpHandler } from "msw";
import type {
  BenchmarkBreakEven,
  BenchmarkHistoryRow,
  BenchmarkIndex,
  BenchmarkIndexBounds,
  BenchmarkListResponse,
  BenchmarkObjective,
  BenchmarkRequest,
  BenchmarkWindow,
  BenchmarkWindowKey,
} from "../api/benchmarkTypes";
import { FIRST_PORTFOLIO_ID, portfolioOf } from "./scope";

/*
 * Os objetivos "ganhar de um índice" FICTÍCIOS dos testes e da demonstração,
 * no formato do servidor (docs/api.md § Ganhar de um índice). Os números do
 * exemplo são os de `domain/benchmark/tests.rs`: carteira 11,20% contra 110%
 * do CDI de 13,65% nos 12 meses.
 */

export const BENCHMARK_LABELS: Record<BenchmarkIndex, string> = {
  cdi: "CDI",
  ipca: "IPCA",
  ibov: "Ibovespa",
  ifix: "IFIX",
  sp500_brl: "S&P 500 em reais",
};

export const WINDOW_KEYS: readonly BenchmarkWindowKey[] = ["12m", "24m", "36m", "60m", "since_start", "since_created"];

/** Uma janela com placar (a de 12 meses do exemplo, abaixo do alvo). */
export function sampleWindow(overrides: Partial<BenchmarkWindow> = {}): BenchmarkWindow {
  return {
    window: "12m",
    state: "scored",
    asked_from: "2025-12-06",
    from: "2025-12-05",
    to: "2026-12-05",
    days: 365,
    portfolio_return_percent: 11.2,
    index_return_percent: 12.42,
    index_as_of: "2026-12-04",
    cut_to_index: false,
    target_return_percent: 13.65,
    excess_percent: -2.1557,
    excess_annual_percent: null,
    percent_of_index: 90.2,
    verdict: "below",
    shadow: { start_value: 100_000, value: 139_116.82, market_value: 136_408.39, difference: -2_708.43, exhausted_on: null },
    catch_up_12m_percent: 15.0808,
    ...overrides,
  };
}

/** Uma janela sem placar, no estado dado. */
export function emptyWindow(window: BenchmarkWindowKey, state: BenchmarkWindow["state"], asked: string | null = null): BenchmarkWindow {
  return {
    window,
    state,
    asked_from: asked,
    from: null,
    to: null,
    days: 0,
    portfolio_return_percent: null,
    index_return_percent: null,
    index_as_of: null,
    cut_to_index: false,
    target_return_percent: null,
    excess_percent: null,
    excess_annual_percent: null,
    percent_of_index: null,
    verdict: null,
    shadow: null,
    catch_up_12m_percent: null,
  };
}

export function sampleBreakEven(overrides: Partial<BenchmarkBreakEven> = {}): BenchmarkBreakEven {
  return {
    target_12m_percent: 13.94,
    fixed_share_percent: 40,
    fixed_rate_percent: 12.6,
    fixed_rate_informed: false,
    rest_needed_percent: 14.83,
    all_fixed: false,
    reason: null,
    ...overrides,
  };
}

/** A frequência histórica: os quatro outros índices × 12, 36 e 60 meses (o S&P 500 em reais só desde 2024: sem janela de 36 nem de 60). */
export function sampleHistory(index: BenchmarkIndex = "cdi"): BenchmarkHistoryRow[] {
  const others = (Object.keys(BENCHMARK_LABELS) as BenchmarkIndex[]).filter((code) => code !== index);
  return others.flatMap((other, i) =>
    [12, 36, 60].map((months, j) => {
      const sp = other === "sp500_brl";
      const windows = sp ? Math.max(0, 20 - (months - 12)) : 180 - months;
      const empty = windows === 0;
      const firstEnd = sp ? "2025-05-31" : `${2011 + months / 12}-12-31`;
      return {
        other,
        label: BENCHMARK_LABELS[other],
        months,
        windows,
        above: Math.round(windows * (0.12 + 0.13 * i + 0.05 * j)),
        min_percent: empty ? null : -18.4 + 3 * j + i,
        median_percent: empty ? null : -4.1 + i + 0.5 * j,
        max_percent: empty ? null : 21.7 - 2 * j + 2 * i,
        first_end: empty ? null : firstEnd,
        last_end: empty ? null : "2026-11-30",
        since: sp ? "2024-05-02" : "2011-01-03",
      };
    }),
  );
}

/** O objetivo do exemplo: 110% do CDI nos 12 meses, abaixo. */
export function sampleBenchmark(overrides: Partial<BenchmarkObjective> = {}): BenchmarkObjective {
  const twelve = sampleWindow();
  return {
    id: "b-1",
    index_code: "cdi",
    index_label: "CDI",
    rule: "percent_of",
    value: 110,
    main_window: "12m",
    created_at: "2026-06-01T12:00:00Z",
    status: "active",
    achieved_at: null,
    achievement: null,
    series_start: "2023-03-10",
    windows: [
      twelve,
      sampleWindow({ window: "24m", asked_from: "2024-12-06", from: "2024-12-05", days: 730, portfolio_return_percent: 26.1, index_return_percent: 25.3, target_return_percent: 28.4, excess_percent: -1.7913, excess_annual_percent: -0.9006, percent_of_index: 103.2, shadow: { start_value: 80_000, value: 141_250, market_value: 139_900, difference: -1_350, exhausted_on: null } }),
      sampleWindow({ window: "36m", asked_from: "2023-12-06", from: "2023-12-05", days: 1096, portfolio_return_percent: 44.6, index_return_percent: 39.2, target_return_percent: 43.9, excess_percent: 0.4864, excess_annual_percent: 0.1618, percent_of_index: 113.8, verdict: "above", shadow: { start_value: 60_000, value: 138_900, market_value: 139_400, difference: 500, exhausted_on: null } }),
      emptyWindow("60m", "short", "2021-12-06"),
      sampleWindow({ window: "since_start", asked_from: "2023-03-10", from: "2023-03-10", days: 1366, portfolio_return_percent: 55.2, index_return_percent: 49.8, target_return_percent: 55.21, excess_percent: -0.0064, excess_annual_percent: -0.0017, percent_of_index: 110.8, verdict: "tie", shadow: { start_value: 20_000, value: 136_420, market_value: 136_408.39, difference: -11.61, exhausted_on: null } }),
      sampleWindow({ window: "since_created", asked_from: "2026-06-01", from: "2026-06-01", days: 187, portfolio_return_percent: 5.9, index_return_percent: 6.1, target_return_percent: 6.73, excess_percent: -0.7777, percent_of_index: 96.7, catch_up_12m_percent: 14.88, shadow: { start_value: 120_000, value: 137_350, market_value: 136_408.39, difference: -941.61, exhausted_on: null } }),
    ],
    break_even: sampleBreakEven(),
    ...overrides,
  };
}

export function sampleIndexBounds(): BenchmarkIndexBounds[] {
  return [
    { code: "cdi", label: "CDI", since: "2011-01-03", until: "2026-12-04" },
    { code: "ipca", label: "IPCA", since: "2011-01-01", until: "2026-11-30" },
    { code: "ibov", label: "Ibovespa", since: "2011-01-03", until: "2026-12-04" },
    { code: "ifix", label: "IFIX", since: "2011-01-03", until: "2026-12-04" },
    { code: "sp500_brl", label: "S&P 500 em reais", since: "2024-05-02", until: "2026-12-04" },
  ];
}

export function sampleBenchmarkList(objectives: BenchmarkObjective[] = []): BenchmarkListResponse {
  return {
    indexes: sampleIndexBounds(),
    forward: { cdi_12m_percent: 12.6, ipca_12m_percent: 4.3, cdi_source: "focus", ipca_source: "focus", survey_date: "2026-11-28" },
    fixed_share_percent: 40,
    objectives,
  };
}

export const benchmarkHandlers: HttpHandler[] = [
  http.get("/api/v1/benchmark-objectives", () => HttpResponse.json(sampleBenchmarkList())),
];

export type FakeBenchmarks = {
  handlers: HttpHandler[];
  /** Os da carteira 1 (a dos testes). */
  list: BenchmarkObjective[];
  /** Os de cada carteira (`all` para "Todas"); a carteira 1 é `list`. */
  byPortfolio: Map<string, BenchmarkObjective[]>;
  requests: Array<{ method: string; path: string; body: unknown }>;
};

/** O objetivo novo a partir do pedido: as seis janelas sem série, como o servidor responde a uma carteira vazia. */
function created(id: string, body: BenchmarkRequest): BenchmarkObjective {
  return sampleBenchmark({
    id,
    index_code: body.index_code,
    index_label: BENCHMARK_LABELS[body.index_code],
    rule: body.rule,
    value: body.value,
    main_window: body.main_window,
    windows: WINDOW_KEYS.map((key) => emptyWindow(key, "no_series")),
    series_start: null,
  });
}

/**
 * Os objetivos de índice em memória, por carteira: criar, trocar e apagar
 * mexem na lista da carteira do pedido; a folha traz a frequência histórica.
 */
export function fakeBenchmarks(initial: BenchmarkObjective[], others: Record<string, BenchmarkObjective[]> = {}): FakeBenchmarks {
  const byPortfolio = new Map<string, BenchmarkObjective[]>();
  byPortfolio.set(FIRST_PORTFOLIO_ID, [...initial]);
  for (const [key, list] of Object.entries(others)) byPortfolio.set(key, [...list]);
  const state: FakeBenchmarks = {
    handlers: [],
    get list() {
      return byPortfolio.get(FIRST_PORTFOLIO_ID) ?? [];
    },
    set list(next: BenchmarkObjective[]) {
      byPortfolio.set(FIRST_PORTFOLIO_ID, next);
    },
    byPortfolio,
    requests: [],
  };
  const listOf = (request: Request) => byPortfolio.get(portfolioOf(request)) ?? [];
  const setList = (request: Request, next: BenchmarkObjective[]) => byPortfolio.set(portfolioOf(request), next);
  const track = (method: string, path: string, body: unknown) => state.requests.push({ method, path, body });
  state.handlers = [
    http.get("/api/v1/benchmark-objectives", ({ request }) => HttpResponse.json(sampleBenchmarkList(listOf(request)))),
    http.get("/api/v1/benchmark-objectives/:id", ({ request, params }) => {
      const rate = new URL(request.url).searchParams.get("fixed_income_rate");
      track("GET", `/api/v1/benchmark-objectives/${String(params.id)}`, rate);
      const found = listOf(request).find((o) => o.id === params.id);
      if (!found) return new HttpResponse(null, { status: 404 });
      return HttpResponse.json({ ...found, break_even: withRate(found.break_even, rate), history: sampleHistory(found.index_code) });
    }),
    http.post("/api/v1/benchmark-objectives", async ({ request }) => {
      const body = (await request.json()) as BenchmarkRequest;
      track("POST", "/api/v1/benchmark-objectives", body);
      const list = listOf(request);
      const next = created(`b-new-${list.length + 1}`, body);
      setList(request, [...list, next]);
      return HttpResponse.json(next, { status: 201 });
    }),
    http.patch("/api/v1/benchmark-objectives/:id", async ({ request, params }) => {
      const body = (await request.json()) as Partial<BenchmarkRequest>;
      track("PATCH", `/api/v1/benchmark-objectives/${String(params.id)}`, body);
      const list = listOf(request);
      const current = list.find((o) => o.id === params.id);
      if (!current) return new HttpResponse(null, { status: 404 });
      const merged: BenchmarkObjective = { ...current, ...body, index_label: BENCHMARK_LABELS[body.index_code ?? current.index_code] };
      // Como o servidor: trocar o alvo apaga a conquista; o mesmo alvo a deixa.
      const same = (["index_code", "rule", "value", "main_window"] as const).every((key) => merged[key] === current[key]);
      const next: BenchmarkObjective = same ? merged : { ...merged, status: "active", achieved_at: null, achievement: null };
      setList(request, list.map((o) => (o.id === current.id ? next : o)));
      return HttpResponse.json(next);
    }),
    http.delete("/api/v1/benchmark-objectives/:id", ({ request, params }) => {
      track("DELETE", `/api/v1/benchmark-objectives/${String(params.id)}`, undefined);
      const list = listOf(request);
      if (!list.some((o) => o.id === params.id)) return new HttpResponse(null, { status: 404 });
      setList(request, list.filter((o) => o.id !== params.id));
      return new HttpResponse(null, { status: 204 });
    }),
  ];
  return state;
}

/** A conta de empate com a taxa pedida: o resto refeito pela fórmula do servidor. */
function withRate(b: BenchmarkBreakEven, rate: string | null): BenchmarkBreakEven {
  if (rate === null || b.target_12m_percent === null || b.fixed_share_percent >= 100) return b;
  const fixed = Number(rate);
  const w = b.fixed_share_percent / 100;
  const rest = ((b.target_12m_percent / 100 - w * (fixed / 100)) / (1 - w)) * 100;
  return { ...b, fixed_rate_percent: fixed, fixed_rate_informed: true, rest_needed_percent: Math.round(rest * 10_000) / 10_000 };
}
