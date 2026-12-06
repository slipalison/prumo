import { request } from "./client";
import { scoped } from "./scope";
import type { BenchmarkListResponse, BenchmarkObjective, BenchmarkRequest } from "./benchmarkTypes";

export const benchmarkKeys = {
  all: ["benchmark-objectives"] as const,
  list: ["benchmark-objectives", "list"] as const,
  sheet: (id: string, fixedRate: number | null) => ["benchmark-objectives", "sheet", id, fixedRate] as const,
};

/** `?fixed_income_rate=12.5`: a taxa da renda fixa na conta de empate (% ao ano); nada = 100% do CDI do Focus. */
function rateQuery(fixedRate: number | null): string {
  return fixedRate === null ? "" : `?fixed_income_rate=${encodeURIComponent(String(fixedRate))}`;
}

export const benchmarkApi = {
  list: () => request<BenchmarkListResponse>("GET", scoped("/benchmark-objectives")),
  sheet: (id: string, fixedRate: number | null) =>
    request<BenchmarkObjective>("GET", scoped(`/benchmark-objectives/${encodeURIComponent(id)}${rateQuery(fixedRate)}`)),
  create: (body: BenchmarkRequest) => request<BenchmarkObjective>("POST", scoped("/benchmark-objectives"), body),
  update: (id: string, body: Partial<BenchmarkRequest>) =>
    request<BenchmarkObjective>("PATCH", scoped(`/benchmark-objectives/${encodeURIComponent(id)}`), body),
  remove: (id: string) => request<undefined>("DELETE", scoped(`/benchmark-objectives/${encodeURIComponent(id)}`)),
};
