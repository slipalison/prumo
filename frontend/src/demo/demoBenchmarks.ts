import type { BenchmarkBreakEven, BenchmarkEffect, BenchmarkObjective } from "../api/benchmarkTypes";
import type { Plan } from "../api/types";
import { emptyWindow, fakeBenchmarks, sampleBenchmark, sampleBreakEven, sampleWindow } from "../test/benchmarkHandlers";
import { SECOND_PORTFOLIO_ID } from "../test/scope";

/*
 * Ganhar de um índice na demonstração: os estados de borda à vista (telas-e).
 * Na carteira 1 ("Aposentadoria"): 110% do CDI abaixo nos 12 meses (com o
 * empate desde o começo e os 60 meses ainda por fechar), IPCA + 6% conquistado
 * (e abaixo hoje, com o placar parado no último IPCA publicado), o Ibovespa com a carteira e o índice negativos, e o S&P 500
 * em reais sem dado desde o começo da carteira. Na carteira 2 ("Reserva"), a
 * carteira nova de 8 meses e a carteira-sombra esgotada. Tudo FICTÍCIO.
 */

const IPCA_FORWARD = 10.558;

function ipcaObjective(): BenchmarkObjective {
  return sampleBenchmark({
    id: "b-ipca",
    index_code: "ipca",
    index_label: "IPCA",
    rule: "spread",
    value: 6,
    main_window: "36m",
    status: "achieved",
    achieved_at: "2026-09-11T22:10:00Z",
    achievement: { at: "2026-09-11T22:10:00Z", index_code: "ipca", index_label: "IPCA", rule: "spread", value: 6, window: "36m", from: "2023-08-31", to: "2026-08-31", portfolio_return_percent: 41.8, target_return_percent: 40.6, excess_percent: 0.8535 },
    windows: [
      sampleWindow({ asked_from: "2025-10-31", from: "2025-10-31", to: "2026-10-31", cut_to_index: true, index_return_percent: 4.6, index_as_of: "2026-10-31", target_return_percent: 10.88, excess_percent: 0.2886, percent_of_index: null, verdict: "above", catch_up_12m_percent: 10.24, shadow: { start_value: 100_000, value: 136_020, market_value: 136_408.39, difference: 388.39, exhausted_on: null } }),
      sampleWindow({ window: "24m", asked_from: "2024-10-31", from: "2024-10-31", to: "2026-10-31", cut_to_index: true, days: 730, portfolio_return_percent: 26.1, index_return_percent: 9.4, index_as_of: "2026-10-31", target_return_percent: 22.9, excess_percent: 2.6037, excess_annual_percent: 1.2933, percent_of_index: null, verdict: "above", catch_up_12m_percent: 7.62, shadow: { start_value: 80_000, value: 137_100, market_value: 139_900, difference: 2_800, exhausted_on: null } }),
      sampleWindow({ window: "36m", asked_from: "2023-10-31", from: "2023-10-31", to: "2026-10-31", cut_to_index: true, days: 1096, portfolio_return_percent: 34.6, index_return_percent: 14.9, index_as_of: "2026-10-31", target_return_percent: 36.85, excess_percent: -1.6441, excess_annual_percent: -0.5511, percent_of_index: null, verdict: "below", catch_up_12m_percent: 12.38, shadow: { start_value: 60_000, value: 141_850, market_value: 139_400, difference: -2_450, exhausted_on: null } }),
      emptyWindow("60m", "short", "2021-12-06"),
      sampleWindow({ window: "since_start", asked_from: "2023-03-10", from: "2023-03-10", to: "2026-10-31", cut_to_index: true, days: 1331, portfolio_return_percent: 55.2, index_return_percent: 17.8, index_as_of: "2026-10-31", target_return_percent: 47.2, excess_percent: 5.4348, excess_annual_percent: 1.4219, percent_of_index: null, verdict: "above", catch_up_12m_percent: 4.86, shadow: { start_value: 20_000, value: 131_900, market_value: 136_408.39, difference: 4_508.39, exhausted_on: null } }),
      sampleWindow({ window: "since_created", asked_from: "2026-06-01", from: "2026-06-01", to: "2026-10-31", cut_to_index: true, days: 152, portfolio_return_percent: 5.9, index_return_percent: 2.2, index_as_of: "2026-10-31", target_return_percent: 5.24, excess_percent: 0.6271, percent_of_index: null, verdict: "above", catch_up_12m_percent: 9.85, shadow: { start_value: 120_000, value: 135_600, market_value: 136_408.39, difference: 808.39, exhausted_on: null } }),
    ],
    break_even: sampleBreakEven({ target_12m_percent: IPCA_FORWARD, rest_needed_percent: 9.2633 }),
  });
}

function ibovObjective(): BenchmarkObjective {
  return sampleBenchmark({
    id: "b-ibov",
    index_code: "ibov",
    index_label: "Ibovespa",
    rule: "spread",
    value: 0,
    main_window: "24m",
    windows: [
      sampleWindow({ index_return_percent: 14.6, target_return_percent: 14.6, excess_percent: -2.9668, percent_of_index: null, catch_up_12m_percent: null, shadow: { start_value: 100_000, value: 140_480, market_value: 136_408.39, difference: -4_071.61, exhausted_on: null } }),
      sampleWindow({ window: "24m", asked_from: "2024-12-06", from: "2024-12-05", days: 730, portfolio_return_percent: -3.1, index_return_percent: -8.4, target_return_percent: -8.4, excess_percent: 5.7860, excess_annual_percent: 2.8509, percent_of_index: null, verdict: "above", catch_up_12m_percent: null, shadow: { start_value: 80_000, value: 131_200, market_value: 139_900, difference: 8_700, exhausted_on: null } }),
      sampleWindow({ window: "36m", asked_from: "2023-12-06", from: "2023-12-05", days: 1096, portfolio_return_percent: 44.6, index_return_percent: 44.6, target_return_percent: 44.6, excess_percent: 0.002, excess_annual_percent: 0.0007, percent_of_index: null, verdict: "tie", catch_up_12m_percent: null, shadow: { start_value: 60_000, value: 139_398, market_value: 139_400, difference: 2, exhausted_on: null } }),
      emptyWindow("60m", "short", "2021-12-06"),
      sampleWindow({ window: "since_start", asked_from: "2023-03-10", from: "2023-03-10", days: 1366, portfolio_return_percent: 55.2, index_return_percent: 38.4, target_return_percent: 38.4, excess_percent: 12.1387, excess_annual_percent: 3.1053, percent_of_index: null, verdict: "above", catch_up_12m_percent: null, shadow: { start_value: 20_000, value: 124_100, market_value: 136_408.39, difference: 12_308.39, exhausted_on: null } }),
      sampleWindow({ window: "since_created", asked_from: "2026-06-01", from: "2026-06-01", days: 187, portfolio_return_percent: 5.9, index_return_percent: 7.1, target_return_percent: 7.1, excess_percent: -1.1204, percent_of_index: null, verdict: "below", catch_up_12m_percent: null, shadow: { start_value: 120_000, value: 137_950, market_value: 136_408.39, difference: -1_541.61, exhausted_on: null } }),
    ],
    break_even: sampleBreakEven({ target_12m_percent: null, rest_needed_percent: null, reason: "no_forward_path" }),
  });
}

function sp500Objective(): BenchmarkObjective {
  return sampleBenchmark({
    id: "b-sp500",
    index_code: "sp500_brl",
    index_label: "S&P 500 em reais",
    rule: "spread",
    value: 0,
    main_window: "since_start",
    windows: [
      sampleWindow({ index_return_percent: 18.2, target_return_percent: 18.2, excess_percent: -5.9222, percent_of_index: null, catch_up_12m_percent: null, shadow: { start_value: 100_000, value: 144_900, market_value: 136_408.39, difference: -8_491.61, exhausted_on: null } }),
      sampleWindow({ window: "24m", asked_from: "2024-12-06", from: "2024-12-05", days: 730, portfolio_return_percent: 26.1, index_return_percent: 41.3, target_return_percent: 41.3, excess_percent: -10.7573, excess_annual_percent: -5.5302, percent_of_index: null, catch_up_12m_percent: null, shadow: { start_value: 80_000, value: 151_200, market_value: 139_900, difference: -11_300, exhausted_on: null } }),
      emptyWindow("36m", "no_index", "2023-12-06"),
      emptyWindow("60m", "short", "2021-12-06"),
      { ...emptyWindow("since_start", "no_index", "2023-03-10"), index_as_of: "2026-12-04" },
      sampleWindow({ window: "since_created", asked_from: "2026-06-01", from: "2026-06-01", days: 187, portfolio_return_percent: 5.9, index_return_percent: 9.3, target_return_percent: 9.3, excess_percent: -3.1107, percent_of_index: null, catch_up_12m_percent: null, shadow: { start_value: 120_000, value: 140_320, market_value: 136_408.39, difference: -3_911.61, exhausted_on: null } }),
    ],
    break_even: sampleBreakEven({ target_12m_percent: null, rest_needed_percent: null, reason: "no_forward_path" }),
  });
}

/** A carteira nova (8 meses de cota): sem 12 meses inteiros, com o placar desde o começo. */
function newPortfolioObjectives(): BenchmarkObjective[] {
  const since = sampleWindow({ window: "since_start", asked_from: "2026-04-02", from: "2026-04-02", to: "2026-12-05", days: 247, portfolio_return_percent: 9.1, index_return_percent: 8.6, target_return_percent: 8.6, excess_percent: 0.4604, percent_of_index: 105.8, verdict: "above", catch_up_12m_percent: 21.06, shadow: { start_value: 5_000, value: 31_250, market_value: 31_410, difference: 160, exhausted_on: null } });
  const cdi = sampleBenchmark({
    id: "b-novo-cdi",
    rule: "percent_of",
    value: 100,
    main_window: "12m",
    created_at: new Date().toISOString(),
    series_start: "2026-04-02",
    windows: [
      emptyWindow("12m", "short", "2025-12-06"),
      emptyWindow("24m", "short", "2024-12-06"),
      emptyWindow("36m", "short", "2023-12-06"),
      emptyWindow("60m", "short", "2021-12-06"),
      since,
      emptyWindow("since_created", "short", "2026-12-06"),
    ],
    break_even: sampleBreakEven({ target_12m_percent: 12.6, fixed_share_percent: 90, rest_needed_percent: 12.6 }),
  });
  const ifix = sampleBenchmark({
    id: "b-novo-ifix",
    index_code: "ifix",
    index_label: "IFIX",
    rule: "spread",
    value: 0,
    main_window: "since_start",
    series_start: "2026-04-02",
    windows: [
      emptyWindow("12m", "short", "2025-12-06"),
      emptyWindow("24m", "short", "2024-12-06"),
      emptyWindow("36m", "short", "2023-12-06"),
      emptyWindow("60m", "short", "2021-12-06"),
      { ...since, index_return_percent: 6.2, target_return_percent: 6.2, excess_percent: 2.7307, percent_of_index: null, catch_up_12m_percent: null, shadow: { start_value: 5_000, value: 0, market_value: 31_410, difference: null, exhausted_on: "2026-07-14" } },
      emptyWindow("since_created", "short", "2026-12-06"),
    ],
    break_even: sampleBreakEven({ target_12m_percent: null, fixed_share_percent: 90, rest_needed_percent: null, reason: "no_forward_path" }),
  });
  return [cdi, ifix];
}

const state = fakeBenchmarks([sampleBenchmark(), ipcaObjective(), ibovObjective(), sp500Objective()], { [SECOND_PORTFOLIO_ID]: newPortfolioObjectives() });

export const demoBenchmarkHandlers = state.handlers;

/** A conta de empate com outra fatia em renda fixa (a do plano depois das compras). */
function shifted(b: BenchmarkBreakEven, share: number): BenchmarkBreakEven {
  if (b.reason !== null || b.target_12m_percent === null || b.fixed_rate_percent === null) return { ...b, fixed_share_percent: share };
  if (share >= 100) return { ...b, fixed_share_percent: 100, all_fixed: true, rest_needed_percent: null };
  const w = share / 100;
  const rest = ((b.target_12m_percent / 100 - w * (b.fixed_rate_percent / 100)) / (1 - w)) * 100;
  return { ...b, fixed_share_percent: share, rest_needed_percent: Math.round(rest * 10_000) / 10_000 };
}

/** O plano da demonstração com `benchmark_effects`: a fatia de renda fixa antes e depois, pelas classes do plano. */
export function withBenchmarkEffects(plan: Plan): Plan {
  const fixed = plan.classes.find((c) => c.asset_class === "fixed_income");
  const before = fixed?.percent_before ?? 0;
  const after = fixed?.percent_after ?? before;
  const effects: BenchmarkEffect[] = state.list
    .filter((o) => o.status === "active")
    .map((o) => ({
      objective_id: o.id,
      scope: "portfolio",
      index_code: o.index_code,
      index_label: o.index_label,
      rule: o.rule,
      value: o.value,
      break_even_before: shifted(o.break_even, before),
      break_even_after: shifted(o.break_even, after),
    }));
  return { ...plan, benchmark_effects: effects };
}
