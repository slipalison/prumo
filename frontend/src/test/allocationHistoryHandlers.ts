import { http, HttpResponse, type HttpHandler } from "msw";
import type { AllocationHistory, AllocationPoint } from "../api/allocationHistoryTypes";
import type { AssetClass, Portfolio } from "../api/types";
import { ASSET_CLASSES } from "../lib/assetClasses";

/*
 * O histórico das fatias FICTÍCIO que acompanha a carteira de exemplo: de
 * nov/2025 a nov/2026, cada ativo anda em linha reta da fatia que tinha (a de
 * hoje, entortada por classe: a renda fixa maior, as ações menores) até a de
 * hoje, com março de 2026 sem foto (a lacuna que a tela não preenche). As metas
 * são as da carteira falsa, registradas desde 01/06/2026.
 */

/** Quanto a fatia de cada classe era no começo, contra a de hoje. */
const START_TILT: Partial<Record<AssetClass, number>> = {
  fixed_income: 1.1,
  br_stocks: 0.6,
  br_reits: 1.25,
  crypto: 1.6,
};

/** O último dia de foto de cada mês; março de 2026 não tem. */
const MONTH_ENDS = [
  "2025-11-28",
  "2025-12-30",
  "2026-01-30",
  "2026-02-27",
  "2026-04-30",
  "2026-05-29",
  "2026-06-30",
  "2026-07-31",
  "2026-08-31",
  "2026-09-30",
  "2026-10-30",
  "2026-11-25",
];

/** A posição do mês na reta de nov/2025 (0) a nov/2026 (1), contando março que ficou sem foto. */
const along = (date: string) => ((Number(date.slice(0, 4)) - 2025) * 12 + Number(date.slice(5, 7)) - 11) / 12;

const round4 = (n: number) => Math.round(n * 10_000) / 10_000;

/** A carteira de um mês, a partir da de hoje; o todo fecha em 100%. */
function pointAt(date: string, portfolio: Portfolio): AllocationPoint {
  const t = along(date);
  const raw = portfolio.assets
    .filter((a) => a.current_value > 0)
    .map((a) => {
      const now = a.current_value / portfolio.total_value;
      return { id: a.id, assetClass: a.asset_class, value: now * (START_TILT[a.asset_class] ?? 1) * (1 - t) + now * t };
    });
  const total = raw.reduce((sum, r) => sum + r.value, 0);
  const assets = raw
    .map((r) => ({ asset_id: r.id, percent: round4((r.value / total) * 100) }))
    .sort((a, b) => b.percent - a.percent);
  const classes = ASSET_CLASSES.flatMap((assetClass) => {
    const percent = raw.filter((r) => r.assetClass === assetClass).reduce((sum, r) => sum + r.value / total, 0) * 100;
    const target = portfolio.classes.find((c) => c.asset_class === assetClass)?.target_percent ?? 0;
    return percent > 0 || target > 0 ? [{ asset_class: assetClass, percent: round4(percent), target_percent: target }] : [];
  });
  return { date, classes, assets };
}

/** O histórico da carteira dada (as classes e os nomes de hoje). */
export function sampleAllocationHistory(portfolio: Portfolio, overrides: Partial<AllocationHistory> = {}): AllocationHistory {
  const shown = portfolio.assets.filter((a) => a.current_value > 0);
  return {
    period: "12m",
    step: "month",
    targets_recorded_from: "2026-06-01",
    assets: shown.map((a) => ({ asset_id: a.id, symbol: a.symbol, name: a.display_name, asset_class: a.asset_class })),
    points: MONTH_ENDS.map((date) => pointAt(date, portfolio)),
    ...overrides,
  };
}

/**
 * `GET /history/allocation` sobre a carteira falsa que `portfolio(request)`
 * devolve (a do prefixo); `hasTargets(request)` é falso em "Todas" com várias.
 */
export function allocationHistoryHandlers(
  portfolio: (request: Request) => Portfolio,
  hasTargets: (request: Request) => boolean = () => true,
): HttpHandler[] {
  return [
    http.get("/api/v1/history/allocation", ({ request }) => {
      const period = new URL(request.url).searchParams.get("period") ?? "12m";
      return HttpResponse.json(sampleAllocationHistory(portfolio(request), { period, has_targets: hasTargets(request) }));
    }),
  ];
}
