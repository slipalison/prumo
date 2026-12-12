import { describe, expect, it } from "vitest";
import { contributionsApi } from "../api/contributions";
import type { ContributionListQuery } from "../api/contributionsTypes";
import { ALL_PORTFOLIOS, setScope } from "../api/scope";
import { getDb } from "../test/handlers";
import { treasuryAsset } from "../test/usTreasuryHandlers";
import { seedDemoContributions } from "./demoContributions";
import { demoExtraAssets } from "./demoHandlers";
import { demoBaseNeed } from "./demoObjectivesDesign";
import { seedDemoPortfolios } from "./demoPortfolios";

const LIST: ContributionListQuery = { kinds: ["buy", "withdrawal", "amortization"], include: [], sort: "date", direction: "desc", page: 1 };

function seed() {
  getDb().assets.push(...demoExtraAssets(), treasuryAsset());
  seedDemoPortfolios();
  seedDemoContributions();
}

describe("Carteira › Aportes na demonstração", () => {
  it("tem o que a página precisa mostrar: meses, troca no dia, saldo inicial, removido e mais de 50 aportes", async () => {
    seed();
    const all = await contributionsApi.overview({ period: "all" });
    expect(all.totals.contributions).toBeGreaterThan(50);
    expect(all.opening).toMatchObject({ unknown_cost_assets: 2 });
    expect(all.excluded).toEqual({ corporate_events: 2, adjustments: 0, transfers: 1, removed_assets: 1 });
    expect(all.history.some((m) => m.contributions === 0)).toBe(true);
    expect(all.origins.aportar).toBeGreaterThan(0);
    expect(all.origins.manual).toBeGreaterThan(0);

    const days = await contributionsApi.days({ period: "all" }, LIST);
    expect(days.total).toBeGreaterThan(50);
    expect(days.days).toHaveLength(50);
    const second = await contributionsApi.days({ period: "all" }, { ...LIST, page: 2 });
    expect(second.days.length).toBeGreaterThan(0);
    const trade = await contributionsApi.days({ period: "custom", from: "2026-03-18", to: "2026-03-18" }, LIST);
    expect(trade.days[0]).toMatchObject({ sold_same_day: true, kind: "contribution" });
  });

  it("em \"Todas\", junta as duas carteiras e a transferência vira uma linha", async () => {
    seed();
    setScope(ALL_PORTFOLIOS);
    const all = await contributionsApi.overview({ period: "12m" });
    expect(all.by_portfolio).toHaveLength(2);
    const moved = await contributionsApi.days({ period: "12m" }, { ...LIST, include: ["transfers"] });
    const transfers = moved.days.filter((d) => d.kind === "transfer");
    expect(transfers).toHaveLength(1);
    expect(transfers[0]?.items[0]?.transfer).not.toBeNull();
    // O CDB da Reserva não tem símbolo: a linha dele em "Para onde foi" filtra pelo id.
    const cdb = all.by_asset.find((a) => a.display_name === "CDB Liquidez Diária Fictício");
    expect(cdb).toMatchObject({ symbol: null, asset_id: "r-cdb" });
    const only = await contributionsApi.overview({ period: "12m", asset_id: "r-cdb" });
    expect(only.totals.bought).toBe(cdb?.bought);
    expect(only.totals.contributions).toBeGreaterThan(0);
  });

  it("o Mês a mês compara com as mesmas contas de Planejar › Objetivos, com o nome de lá", async () => {
    seed();
    const { references } = await contributionsApi.overview({ period: "12m" });
    const need = demoBaseNeed("o-1");
    expect(need).not.toBeNull();
    expect(references.find((r) => r.kind === "objective_need" && r.objective_id === "o-1")).toMatchObject({
      label: "Patrimônio total",
      monthly: need?.required.amount,
      deadline: need?.deadline,
    });
    expect(references.map((r) => r.label)).toEqual(["Patrimônio total", "Renda mensal (todo mês)", "Renda mensal (todo mês)", "Valor em Fundos Imobiliários"]);
  });
});
