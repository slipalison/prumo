import type {
  ContributionByAsset,
  ContributionByClass,
  ContributionHistoryMonth,
  ContributionMonth,
  ContributionPoint,
  ContributionsOverview,
} from "../api/contributionsTypes";

/*
 * Um `ContributionsOverview` montado à mão, para os painéis de Carteira ›
 * Aportes testados sozinhos: cada teste troca só o que importa para ele.
 * FICTÍCIO (doze meses até 25/11/2026, como o banco falso).
 */

export function sampleOverview(patch: Partial<ContributionsOverview> = {}): ContributionsOverview {
  return {
    today: "2026-11-25",
    period: { key: "12m", from: "2025-12-01", to: "2026-11-25", months: 12 },
    previous: { from: "2024-12-01", to: "2025-11-30", covered: true },
    first_buy: "2024-04-10",
    filtered: false,
    totals: {
      contributions: 6,
      contributions_unfiltered: 6,
      buys: 8,
      assets: 3,
      bought: 9_000,
      fees: 4.5,
      withdrawn: 500,
      net: 8_500,
      mean: 1_500,
      median: 1_200,
      monthly_mean: 750,
      largest: { date: "2026-03-10", portfolio_id: "p-1", value: 3_000 },
      months_with: 5,
      months_total: 12,
      streak: { months: 3, until: "2026-11" },
      last: { date: "2026-11-10", portfolio_id: "p-1", value: 1_000 },
    },
    previous_totals: null,
    months: [],
    history: [],
    rolling_12m: [],
    points: [],
    by_class: [],
    by_asset: [],
    by_portfolio: null,
    origins: { b3: 4, manual: 2, aportar: 0 },
    references: [],
    opening: null,
    excluded: { corporate_events: 0, adjustments: 0, transfers: 0, removed_assets: 0 },
    bridges: null,
    ...patch,
  };
}

/** Um mês do Mês a mês: com compra, um aporte; o líquido é a compra menos a retirada. */
export function overviewMonth(month: string, bought: number, patch: Partial<ContributionMonth> = {}): ContributionMonth {
  const withdrawn = patch.withdrawn ?? 0;
  return {
    month,
    bought,
    withdrawn,
    net: bought - withdrawn,
    contributions: bought > 0 ? 1 : 0,
    until: null,
    by_class: null,
    by_portfolio: null,
    ...patch,
  };
}

/** Um mês do Calendário (o livro inteiro, sem o período). */
export function historyMonth(month: string, bought: number, patch: Partial<ContributionHistoryMonth> = {}): ContributionHistoryMonth {
  const withdrawn = patch.withdrawn ?? 0;
  return { month, bought, withdrawn, net: bought - withdrawn, contributions: bought > 0 ? 1 : 0, until: null, ...patch };
}

export const point = (date: string, value: number, portfolio_id = "p-1"): ContributionPoint => ({ date, portfolio_id, value });

export function classShare(asset_class: ContributionByClass["asset_class"], bought: number, share: number, patch: Partial<ContributionByClass> = {}): ContributionByClass {
  return { asset_class, bought, share, contributions: 1, mean: bought, last: "2026-10-01", withdrawn: 0, ...patch };
}

export function assetShare(symbol: string | null, bought: number, share: number, patch: Partial<ContributionByAsset> = {}): ContributionByAsset {
  return {
    symbol,
    asset_id: symbol === null ? "a-sem-codigo" : null,
    asset_class: "br_reits",
    display_name: symbol ?? "Título sem código",
    unit: "unit",
    listed_on_b3: true,
    treasury: false,
    quantity: 10,
    purchase_average_price: bought / 10,
    bought,
    share,
    contributions: 1,
    mean: bought,
    last: "2026-10-01",
    ...patch,
  };
}
