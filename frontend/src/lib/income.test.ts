import { describe, expect, it } from "vitest";
import type { IncomeMonth, IncomePayer } from "../api/incomeTypes";
import { barGeometry, barsSummary, isUsFixedIncome, isUsListed, monthLabel, monthShort, payerSlices, previewAmounts } from "./income";

const money = (value: number) => `R$ ${value.toFixed(2)}`;

describe("previewAmounts", () => {
  it("tira 15% de IR do JCP pago até 2025 e 17,5% desde 2026", () => {
    expect(previewAmounts("jcp", 0.5, 1000, "2025-12-31")).toEqual({ gross: 500, withholding: 75, net: 425 });
    expect(previewAmounts("jcp", 0.5, 1000, "2026-01-02")).toEqual({ gross: 500, withholding: 87.5, net: 412.5 });
  });

  it("dividendo e rendimento de FII não têm IR retido", () => {
    expect(previewAmounts("dividend", 1.1, 10, "2026-03-02")).toEqual({ gross: 11, withholding: 0, net: 11 });
    expect(previewAmounts("reit_income", 0.93, 7, "2026-03-02")).toEqual({ gross: 6.51, withholding: 0, net: 6.51 });
  });

  it("retenção nos EUA por tipo: 30% no dividendo de ação e de REIT, nada no juro de Treasury", () => {
    const stock = { asset_class: "intl_stocks", listed_on_b3: false, treasury: false } as const;
    const reit = { asset_class: "us_reits", listed_on_b3: false, treasury: false } as const;
    const treasury = { asset_class: "intl_fixed_income", listed_on_b3: false, treasury: false } as const;
    expect(previewAmounts("dividend", 2, 10, "2026-03-02", undefined, isUsListed(stock))).toEqual({ gross: 20, withholding: 6, net: 14 });
    expect(previewAmounts("reit_income", 2, 10, "2026-03-02", undefined, isUsListed(reit))).toEqual({ gross: 20, withholding: 6, net: 14 });
    expect(isUsListed(treasury)).toBe(false);
    expect(isUsFixedIncome(treasury)).toBe(true);
    expect(isUsFixedIncome(stock)).toBe(false);
    expect(previewAmounts("other", 2, 10, "2026-03-02", undefined, isUsListed(treasury))).toEqual({ gross: 20, withholding: 0, net: 20 });
    // O BDR é da B3: o valor já vem líquido da depositária.
    expect(isUsListed({ ...stock, listed_on_b3: true })).toBe(false);
  });

  it("o IR informado vale mais que a regra do tipo", () => {
    expect(previewAmounts("dividend", 2, 10, "2026-03-02", 6)).toEqual({ gross: 20, withholding: 6, net: 14 });
  });
});

describe("datas e meses", () => {
  it("escreve o mês e o dia sem passar por fuso", () => {
    expect(monthShort("2026-11")).toBe("nov");
    expect(monthLabel("2026-01")).toBe("jan/26");
    expect(monthShort("2026-13")).toBe("2026-13");
  });
});

describe("payerSlices", () => {
  const payer = (label: string, total: number, percent: number): IncomePayer => ({
    asset_id: null,
    label,
    total,
    percent,
    yield_on_cost: { income_12m: total, basis: "received", cost: 1000, percent: total / 10, gap: null, message: null },
  });

  it("mostra todos quando são poucos", () => {
    const slices = payerSlices([payer("A", 70, 70), payer("B", 30, 30)]);
    expect(slices.map((s) => s.label)).toEqual(["A", "B"]);
    expect(new Set(slices.map((s) => s.color)).size).toBe(2);
  });

  it("junta o que passa de seis em Outros", () => {
    const many = Array.from({ length: 9 }, (_, i) => payer(`P${i}`, 10, 11.1));
    const slices = payerSlices(many);
    expect(slices).toHaveLength(7);
    expect(slices[6]).toMatchObject({ key: "others", label: "Outros (3)", total: 30, percent: 33.3, yield: null });
    // Cada pagador mostrado leva o próprio yield; o grupo "Outros" não tem um só.
    expect(slices[0]?.yield?.percent).toBe(1);
  });

  it("guarda quem está em Outros, do maior ao menor, com as cores em ciclo", () => {
    const many = Array.from({ length: 15 }, (_, i) => payer(`P${i}`, 100 - i, 6));
    const others = payerSlices(many)[6];
    expect(others?.members.map((m) => m.label)).toEqual(many.slice(6).map((p) => p.label));
    expect(others?.members[0]).toMatchObject({ key: "P6", total: 94, percent: 6 });
    expect(others?.members[0]?.color).toBe(others?.members[6]?.color);
    expect(others?.members[0]?.color).not.toBe(others?.members[1]?.color);
    expect(payerSlices(many)[0]?.members).toEqual([]);
  });

  it("usa o id do ativo como chave quando há", () => {
    expect(payerSlices([{ ...payer("A", 1, 100), asset_id: "a-1" }])[0]?.key).toBe("a-1");
  });
});

describe("gráfico de barras", () => {
  const months: IncomeMonth[] = [
    { month: "2026-10", received: 50, upcoming: 0 },
    { month: "2026-11", received: 100, upcoming: 50 },
  ];

  it("empilha o recebido e o a receber na mesma coluna", () => {
    const [first, second] = barGeometry(months, 200, 100, 200);
    expect(first).toMatchObject({ month: "2026-10", receivedHeight: 25, upcomingHeight: 0 });
    expect(second).toMatchObject({ month: "2026-11", receivedHeight: 50, upcomingHeight: 25 });
    expect(second && first && second.x > first.x).toBe(true);
    expect(barGeometry([], 200, 100, 200)).toEqual([]);
  });

  it("descreve o gráfico para o leitor de tela", () => {
    expect(barsSummary(months, money)).toBe("Renda dos últimos 12 meses: R$ 150.00 recebidos. Maior mês: nov/26, R$ 150.00.");
    expect(barsSummary([{ month: "2026-11", received: 0, upcoming: 0 }], money)).toMatch(/nenhum provento/);
    expect(barsSummary([], money)).toMatch(/nenhum provento/);
  });
});

describe("previewAmounts: ativo dos EUA", () => {
  it("dividendo e rendimento retêm 30%; BDR, JCP e amortização seguem a regra deles", () => {
    expect(previewAmounts("dividend", 2, 10, "2026-03-02", undefined, true)).toEqual({ gross: 20, withholding: 6, net: 14 });
    expect(previewAmounts("reit_income", 1, 7, "2026-03-02", undefined, true)).toEqual({ gross: 7, withholding: 2.1, net: 4.9 });
    expect(previewAmounts("dividend", 2, 10, "2026-03-02")).toEqual({ gross: 20, withholding: 0, net: 20 });
    expect(previewAmounts("amortization", 2, 10, "2026-03-02", undefined, true).withholding).toBe(0);
    expect(previewAmounts("dividend", 2, 10, "2026-03-02", 0, true).withholding).toBe(0);
  });
});
