import { describe, expect, it } from "vitest";
import type { Plan } from "../api/types";
import { samplePlan } from "../test/fixtures";
import { withBenchmarkEffects } from "./demoBenchmarks";

/** O plano com a Renda Fixa saindo de `before` e indo para `after` (% da carteira). */
function planWith(before: number, after: number): Plan {
  const plan = samplePlan();
  const fixed = plan.classes.find((c) => c.asset_class === "fixed_income");
  const others = plan.classes.filter((c) => c.asset_class !== "fixed_income");
  return { ...plan, classes: fixed ? [{ ...fixed, percent_before: before, percent_after: after }, ...others] : others };
}

describe("o efeito dos objetivos de índice no plano da demonstração", () => {
  it("só os ativos, com a conta de empate refeita pela fatia da Renda Fixa", () => {
    const effects = withBenchmarkEffects(planWith(40, 30)).benchmark_effects ?? [];
    expect(effects.map((e) => e.index_code)).toEqual(["cdi", "ibov", "sp500_brl"]);
    const cdi = effects[0];
    expect(cdi?.break_even_before.rest_needed_percent).toBeCloseTo(14.83, 2);
    // Menos Renda Fixa: o resto carrega mais da conta, e precisa render menos acima da taxa dela.
    expect(cdi?.break_even_after.fixed_share_percent).toBe(30);
    expect(cdi?.break_even_after.rest_needed_percent).toBeLessThan(cdi?.break_even_before.rest_needed_percent ?? 0);
    // Sem caminho para frente (Ibovespa), só a fatia muda.
    expect(effects[1]?.break_even_after).toMatchObject({ fixed_share_percent: 30, reason: "no_forward_path" });
  });

  it("carteira toda em Renda Fixa e plano sem a classe", () => {
    const all = withBenchmarkEffects(planWith(100, 100)).benchmark_effects ?? [];
    expect(all[0]?.break_even_after).toMatchObject({ all_fixed: true, rest_needed_percent: null });
    const plan = samplePlan();
    const none = withBenchmarkEffects({ ...plan, classes: plan.classes.filter((c) => c.asset_class !== "fixed_income") }).benchmark_effects ?? [];
    expect(none[0]?.break_even_before.fixed_share_percent).toBe(0);
  });
});
