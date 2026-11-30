import { describe, expect, it } from "vitest";
import {
  averageMonthlyContribution,
  durationText,
  futureValue,
  incomeByYield,
  incomeNeed,
  magicNumber,
  monthlyRate,
  monthsToTarget,
  reserve,
  yearByYear,
} from "./calculators";

describe("juros compostos", () => {
  it("converte a taxa anual na mensal equivalente", () => {
    expect(monthlyRate(0)).toBe(0);
    expect((1 + monthlyRate(12)) ** 12).toBeCloseTo(1.12, 10);
  });

  it("sem taxa, o saldo é o que pôs", () => {
    expect(futureValue({ initial: 1000, monthly: 100, annualRate: 0 }, 12)).toBe(2200);
  });

  it("calcula o saldo à mão (R$ 10 mil a 12% ao ano, sem aporte, por 2 anos)", () => {
    expect(futureValue({ initial: 10_000, monthly: 0, annualRate: 12 }, 24)).toBeCloseTo(12_544, 6);
  });

  it("soma os aportes de fim de mês (R$ 1 mil por mês a 0,5% ao mês efetivo)", () => {
    const annual = (1.005 ** 12 - 1) * 100;
    // Anuidade: 1000 × ((1,005^12 − 1) ÷ 0,005) = 12.335,56
    expect(futureValue({ initial: 0, monthly: 1000, annualRate: annual }, 12)).toBeCloseTo(12_335.56, 2);
  });

  it("acha o menor mês em que o saldo chega à meta", () => {
    const cases = [
      { initial: 0, monthly: 1000, annualRate: 8 },
      { initial: 50_000, monthly: 0, annualRate: 10 },
      { initial: 5000, monthly: 500, annualRate: 0 },
      { initial: 100_000, monthly: 2500, annualRate: 6.5 },
    ];
    for (const input of cases) {
      const target = 500_000;
      const months = monthsToTarget(input, target);
      expect(months).not.toBeNull();
      expect(futureValue(input, months ?? 0)).toBeGreaterThanOrEqual(target);
      expect(futureValue(input, (months ?? 0) - 1)).toBeLessThan(target);
    }
  });

  it("meta já alcançada dá zero; sem como chegar dá nulo", () => {
    expect(monthsToTarget({ initial: 2000, monthly: 0, annualRate: 5 }, 1000)).toBe(0);
    expect(monthsToTarget({ initial: 0, monthly: 0, annualRate: 5 }, 1000)).toBeNull();
    expect(monthsToTarget({ initial: 1000, monthly: 0, annualRate: 0 }, 2000)).toBeNull();
    expect(monthsToTarget({ initial: 1000, monthly: 0, annualRate: -5 }, 2000)).toBeNull();
    // Passa de 100 anos.
    expect(monthsToTarget({ initial: 0, monthly: 1, annualRate: 0 }, 1_000_000)).toBeNull();
    expect(monthsToTarget({ initial: 1, monthly: 0, annualRate: 1 }, 0)).toBeNull();
    expect(monthsToTarget({ initial: 1, monthly: 1, annualRate: 1 }, Number.NaN)).toBeNull();
  });

  it("com taxa negativa e aporte, o aporte ainda pode alcançar a meta", () => {
    const input = { initial: 0, monthly: 1000, annualRate: -2 };
    const months = monthsToTarget(input, 10_000);
    expect(months).not.toBeNull();
    expect(futureValue(input, months ?? 0)).toBeGreaterThanOrEqual(10_000);
    expect(futureValue(input, (months ?? 0) - 1)).toBeLessThan(10_000);
  });

  it("monta o saldo ano a ano", () => {
    const rows = yearByYear({ initial: 1000, monthly: 100, annualRate: 0 }, 3);
    expect(rows.map((r) => r.year)).toEqual([1, 2, 3]);
    expect(rows[2]).toEqual({ year: 3, invested: 4600, balance: 4600, interest: 0 });
  });

  it("escreve a duração", () => {
    expect(durationText(0)).toBe("0 meses");
    expect(durationText(1)).toBe("1 mês");
    expect(durationText(12)).toBe("1 ano");
    expect(durationText(15)).toBe("1 ano e 3 meses");
    expect(durationText(87)).toBe("7 anos e 3 meses");
  });
});

describe("reserva de emergência", () => {
  it("calcula a meta, o que falta e em quanto tempo completa", () => {
    const r = reserve({ monthlyExpense: 4000, months: 6, saved: 9000, monthlySaving: 1000 });
    expect(r.target).toBe(24_000);
    expect(r.missing).toBe(15_000);
    expect(r.covered).toBeCloseTo(0.375, 10);
    expect(r.monthsCovered).toBeCloseTo(2.25, 10);
    expect(r.monthsToComplete).toBe(15);
  });

  it("arredonda o tempo para cima e trata os extremos", () => {
    expect(reserve({ monthlyExpense: 1000, months: 3, saved: 0, monthlySaving: 700 }).monthsToComplete).toBe(5);
    expect(reserve({ monthlyExpense: 1000, months: 3, saved: 0, monthlySaving: 0 }).monthsToComplete).toBeNull();
    const done = reserve({ monthlyExpense: 1000, months: 3, saved: 5000, monthlySaving: 0 });
    expect(done.missing).toBe(0);
    expect(done.monthsToComplete).toBe(0);
    expect(done.covered).toBe(1);
    expect(reserve({ monthlyExpense: 0, months: 6, saved: 0, monthlySaving: 0 }).covered).toBe(0);
  });
});

describe("renda com proventos", () => {
  it("calcula o patrimônio que paga a renda", () => {
    const need = incomeNeed(5000, 8, 300_000);
    expect(need?.required).toBeCloseTo(750_000, 6);
    expect(need?.missing).toBeCloseTo(450_000, 6);
    expect(need?.incomeToday).toBeCloseTo(2000, 6);
    expect(need?.covered).toBeCloseTo(0.4, 10);
  });

  it("já paga: nada falta e cobre tudo", () => {
    const need = incomeNeed(1000, 10, 500_000);
    expect(need?.missing).toBe(0);
    expect(need?.covered).toBe(1);
  });

  it("rendimento que não é positivo não tem conta", () => {
    expect(incomeNeed(1000, 0, 0)).toBeNull();
    expect(incomeNeed(1000, -3, 0)).toBeNull();
    expect(incomeNeed(-1, 8, 0)).toBeNull();
    // Número que não é número (campo em branco) também fica sem resposta.
    expect(incomeNeed(Number.NaN, 8, 0)).toBeNull();
    expect(incomeNeed(1000, Number.NaN, 0)).toBeNull();
  });

  it("compara a mesma renda a vários rendimentos", () => {
    const rows = incomeByYield(1000, [6, 12, 0]);
    expect(rows).toHaveLength(2);
    expect(rows[0]?.required).toBeCloseTo(200_000, 6);
    expect(rows[1]?.required).toBeCloseTo(100_000, 6);
  });
});

describe("número mágico", () => {
  it("é o teto do preço pelo rendimento", () => {
    expect(magicNumber(100, 0.9, null)).toEqual({ needed: 112, owned: null, missing: null, cost: null });
    expect(magicNumber(8.37, 0.09, 0)?.needed).toBe(93);
  });

  it("sem preço ou rendimento de verdade (zero, negativo ou NaN), sem número", () => {
    expect(magicNumber(0, 0.9, null)).toBeNull();
    expect(magicNumber(100, -1, null)).toBeNull();
    expect(magicNumber(Number.NaN, 0.9, null)).toBeNull();
    expect(magicNumber(100, Number.NaN, null)).toBeNull();
  });

  it("não erra por ponto flutuante quando a divisão é exata", () => {
    // 0,07 ÷ 0,01 e 0,27 ÷ 0,09 fecham em inteiro: em ponto flutuante a conta direta passa do inteiro.
    expect(Math.ceil(0.07 / 0.01)).toBe(8);
    expect(Math.ceil(0.27 / 0.09)).toBe(4);
    expect(magicNumber(0.07, 0.01, null)?.needed).toBe(7);
    expect(magicNumber(0.27, 0.09, null)?.needed).toBe(3);
    expect(magicNumber(140.8, 1.1, null)?.needed).toBe(128);
    expect(magicNumber(1.1, 0.1, null)?.needed).toBe(11);
    expect(magicNumber(0.7, 0.1, null)?.needed).toBe(7);
  });

  it("diz quantas faltam e quanto custariam", () => {
    const m = magicNumber(142, 0.95, 10);
    expect(m).toEqual({ needed: 150, owned: 10, missing: 140, cost: 19_880 });
  });

  it("quem já passou do número não tem falta nem custo", () => {
    const m = magicNumber(8.37, 0.09, 100);
    expect(m?.missing).toBe(0);
    expect(m?.cost).toBe(0);
  });

  it("sem preço ou rendimento positivos, sem conta", () => {
    expect(magicNumber(0, 1, 0)).toBeNull();
    expect(magicNumber(10, 0, 0)).toBeNull();
    expect(magicNumber(10, -1, 0)).toBeNull();
  });

  it("o resultado nunca deixa o rendimento do mês abaixo de uma cota", () => {
    for (const [price, yieldPerShare] of [
      [9.87, 0.0953],
      [102.35, 0.8],
      [8.37, 0.08],
      [55.5, 0.5],
    ] as const) {
      const needed = magicNumber(price, yieldPerShare, null)?.needed ?? 0;
      expect(needed * yieldPerShare).toBeGreaterThanOrEqual(price - 1e-9);
      expect((needed - 1) * yieldPerShare).toBeLessThan(price);
    }
  });
});

describe("aporte médio", () => {
  const now = new Date("2026-11-25T12:00:00Z");
  it("soma os últimos 12 meses e divide por 12", () => {
    const list = [
      { created_at: "2026-10-01T12:00:00Z", amount: 3000 },
      { created_at: "2026-01-15T12:00:00Z", amount: 3000 },
      // Há mais de um ano: fica fora.
      { created_at: "2025-10-01T12:00:00Z", amount: 99_999 },
    ];
    expect(averageMonthlyContribution(list, now)).toBe(500);
  });

  it("sem aporte no período, nulo", () => {
    expect(averageMonthlyContribution([], now)).toBeNull();
    expect(averageMonthlyContribution([{ created_at: "2020-01-01T00:00:00Z", amount: 10 }], now)).toBeNull();
  });
});
