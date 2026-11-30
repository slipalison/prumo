import { request } from "./client";
import { scoped } from "./scope";
import type { HeatmapParams, HistoryParams, IncomeHeatmap, IncomeHistory } from "./incomeHistoryTypes";

const query = (params: Record<string, string>) => new URLSearchParams(params).toString();

export const incomeHistoryApi = {
  history: (params: HistoryParams) => request<IncomeHistory>("GET", scoped(`/income/history?${query(params)}`)),
  heatmap: (params: HeatmapParams) => request<IncomeHeatmap>("GET", scoped(`/income/heatmap?${query(params)}`)),
};
