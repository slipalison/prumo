import { request } from "./client";
import { scoped } from "./scope";
import type { Analysis, AnalysisConfig, ConfigRequest } from "./analysisTypes";

export const analysisKeys = {
  all: ["analysis"] as const,
  config: ["analysis", "config"] as const,
};

export const analysisApi = {
  analysis: () => request<Analysis>("GET", scoped("/analysis")),
  config: () => request<AnalysisConfig>("GET", scoped("/analysis/rules")),
  saveConfig: (body: ConfigRequest) => request<AnalysisConfig>("PUT", scoped("/analysis/rules"), body),
};
