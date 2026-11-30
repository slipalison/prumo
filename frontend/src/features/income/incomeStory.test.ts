import { describe, expect, it } from "vitest";
import type { IncomeMonth } from "../../api/incomeTypes";
import { createMoney } from "../../lib/money";
import { closedMonths, monthlySubtitle, monthlyTitle, monthRange, monthsAtGoal } from "./incomeStory";

const money = createMoney(false);
const hidden = createMoney(true);
const TODAY = "2026-11-30";

/** Doze meses fictícios: novembro é o mês de hoje (com parte a receber). */
const MONTHS: IncomeMonth[] = [
  { month: "2025-12", received: 0, upcoming: 0 },
  { month: "2026-01", received: 380, upcoming: 0 },
  { month: "2026-02", received: 420, upcoming: 0 },
  { month: "2026-03", received: 0, upcoming: 0 },
  { month: "2026-04", received: 520, upcoming: 0 },
  { month: "2026-05", received: 560, upcoming: 0 },
  { month: "2026-06", received: 0, upcoming: 0 },
  { month: "2026-07", received: 600, upcoming: 0 },
  { month: "2026-08", received: 620, upcoming: 0 },
  { month: "2026-09", received: 0, upcoming: 0 },
  { month: "2026-10", received: 640, upcoming: 0 },
  { month: "2026-11", received: 700, upcoming: 900 },
];

const FULL = MONTHS.map((m) => ({ ...m, received: m.received || 150 }));

describe("meses fechados", () => {
  it("são os anteriores ao mês de hoje", () => {
    expect(closedMonths(MONTHS, TODAY)).toHaveLength(11);
    expect(monthsAtGoal(MONTHS, TODAY, 500)).toEqual(new Set(["2026-04", "2026-05", "2026-07", "2026-08", "2026-10"]));
    expect(monthRange(FULL, TODAY)).toMatchObject({ min: { month: "2025-12" }, max: { month: "2026-10" } });
    expect(monthRange([], TODAY)).toBeNull();
  });
});

describe("monthlyTitle", () => {
  it("com meta: em quantos meses fechados o recebido chegou a ela", () => {
    expect(monthlyTitle(MONTHS, TODAY, 500, money)).toMatch(/^5 dos 11 meses fechados chegaram à meta de R\$\s500,00$/);
    expect(monthlyTitle(MONTHS, TODAY, 630, money)).toMatch(/^1 dos 11 meses fechados chegou à meta de R\$\s630,00$/);
    expect(monthlyTitle(MONTHS, TODAY, 5000, money)).toMatch(/^Nenhum dos 11 meses fechados chegou à meta de R\$\s5\smil$/);
    expect(monthlyTitle(FULL, TODAY, 100, money)).toMatch(/^Todos os 11 meses fechados chegaram à meta de R\$\s100,00$/);
  });

  it("um mês fechado só", () => {
    const two = MONTHS.slice(-2);
    expect(monthlyTitle(two, TODAY, 500, money)).toMatch(/^O único mês fechado chegou à meta/);
    expect(monthlyTitle(two, TODAY, 5000, money)).toMatch(/^O único mês fechado não chegou à meta/);
    expect(monthlyTitle(two, TODAY, null, money)).toMatch(/^A renda foi de R\$\s640,00 no mês fechado$/);
  });

  it("sem meta: os meses sem provento ou de quanto a quanto a renda foi", () => {
    expect(monthlyTitle(MONTHS, TODAY, null, money)).toBe("4 dos 11 meses fechados ficaram sem provento");
    expect(monthlyTitle(MONTHS.map((m, i) => (i === 0 ? m : { ...m, received: m.received || 90 })), TODAY, null, money)).toBe(
      "1 dos 11 meses fechados ficou sem provento",
    );
    expect(monthlyTitle(FULL, TODAY, null, money)).toMatch(/^A renda foi de R\$\s150,00 a R\$\s640,00 por mês nos 11 meses fechados$/);
  });

  it("nada recebido ou nenhum mês fechado", () => {
    const zero = MONTHS.map((m) => ({ ...m, received: 0 }));
    expect(monthlyTitle(zero, TODAY, 500, money)).toBe("Nenhum provento nos 11 meses fechados");
    expect(monthlyTitle(zero.slice(-2), TODAY, 500, money)).toBe("O único mês fechado ficou sem provento");
    expect(monthlyTitle(MONTHS.slice(-1), TODAY, 500, money)).toBe("Renda por mês");
  });

  it("olho fechado: a meta e os valores saem com a máscara, a contagem fica", () => {
    expect(monthlyTitle(MONTHS, TODAY, 500, hidden)).toBe("5 dos 11 meses fechados chegaram à meta de R$ ••••");
    expect(monthlyTitle(FULL, TODAY, null, hidden)).toBe("A renda foi de R$ •••• a R$ •••• por mês nos 11 meses fechados");
  });
});

describe("monthlySubtitle", () => {
  it("diz o que o gráfico mede e de quando a quando", () => {
    expect(monthlySubtitle(MONTHS)).toBe("Proventos líquidos por mês, de dez/2025 a nov/2026");
    expect(monthlySubtitle([])).toBe("Proventos líquidos por mês");
  });
});
