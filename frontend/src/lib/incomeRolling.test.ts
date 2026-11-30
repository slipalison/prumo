import { describe, expect, it } from "vitest";
import type { HistoryBucket } from "../api/incomeHistoryTypes";
import { historyFrom, type FakeIncome } from "../test/incomeHistoryHandlers";
import { shiftMonth } from "./incomeHistory";
import { reachedGoalSince, rollingTwelve, yearBefore, type RollingPoint } from "./incomeRolling";

const bucket = (start: string, received: number, upcoming = 0): HistoryBucket => ({ start, received, upcoming, groups: [] });

/** `n` meses seguidos a partir de `first`, cada um com o valor de `amount(índice)`. */
const months = (first: string, n: number, amount: (index: number) => number): HistoryBucket[] =>
  Array.from({ length: n }, (_, index) => bucket(shiftMonth(first, index), amount(index)));

/** Um FII fictício que paga R$ 100 por mês no dia 10 e R$ 150 desde jan/2026, de mai/2024 a nov/2026. */
function fakeLedger(): FakeIncome[] {
  return months("2024-05", 31, () => 0).map(({ start }) => {
    const net = start >= "2026-01" ? 150 : 100;
    return { pay: `${start}-10`, record: `${start}-01`, gross: net, net, asset: null, label: "FICT11" };
  });
}

/** A conta do resumo do servidor, feita à mão: o recebido nos 12 meses civis que terminam em `last`. */
function windowTotal(incomes: FakeIncome[], last: string, today: string): number {
  const first = shiftMonth(last, -11);
  return incomes
    .filter((i) => i.pay.slice(0, 7) >= first && i.pay.slice(0, 7) <= last && i.pay <= today)
    .reduce((acc, i) => acc + i.net, 0);
}

describe("rollingTwelve", () => {
  it("começa quando o livro completa a primeira janela de 12 meses", () => {
    const points = rollingTwelve(months("2025-01", 14, () => 10), "2026-02-15");
    expect(points.map((p) => p.month)).toEqual(["2025-12", "2026-01", "2026-02"]);
    expect(points.map((p) => p.total)).toEqual([120, 120, 120]);
  });

  it("sem 12 meses de livro não há ponto: meia janela não se compara", () => {
    expect(rollingTwelve(months("2026-01", 11, () => 10), "2026-11-20")).toEqual([]);
    expect(rollingTwelve([], "2026-11-20")).toEqual([]);
  });

  it("soma só o recebido: o a receber e os meses depois de hoje ficam de fora", () => {
    const buckets = [...months("2025-12", 12, () => 10), bucket("2026-12", 0, 50), bucket("2027-01", 0, 50)];
    buckets[11] = bucket("2026-11", 10, 90);
    const points = rollingTwelve(buckets, "2026-11-25");
    expect(points).toEqual([{ month: "2026-11", total: 120 }]);
  });

  it("soma centavos sem deixar resto de ponto flutuante", () => {
    const points = rollingTwelve(months("2026-01", 12, (i) => (i % 2 === 0 ? 0.1 : 0.2)), "2026-12-05");
    expect(points).toEqual([{ month: "2026-12", total: 1.8 }]);
  });

  it("bate com a janela do resumo do servidor em todo mês, inclusive o de hoje e o de 12 meses atrás", () => {
    const incomes = fakeLedger();
    const today = "2026-11-25";
    const history = historyFrom(incomes, { interval: "month", basis: "payment", group: "total", value: "net" }, today);
    const points = rollingTwelve(history.buckets, history.today);
    expect(points).toHaveLength(31 - 11);
    for (const point of points) expect(point.total).toBe(windowTotal(incomes, point.month, today));
    // O `total_12m` do topo é o último ponto, e o `total_prev_12m`, o de 12 meses antes.
    const last = points.at(-1);
    expect(last?.total).toBe(windowTotal(incomes, "2026-11", today));
    expect(yearBefore(points)?.total).toBe(windowTotal(incomes, "2025-11", today));
    expect(yearBefore(points)?.total).toBe(1200);
    expect(last?.total).toBe(1750);
  });
});

describe("yearBefore", () => {
  const points: RollingPoint[] = [
    { month: "2025-11", total: 100 },
    { month: "2025-12", total: 110 },
    { month: "2026-11", total: 150 },
  ];

  it("é o ponto exatamente 12 meses antes do último", () => {
    expect(yearBefore(points)).toEqual({ month: "2025-11", total: 100 });
  });

  it("é nulo quando o livro não chega até lá ou não há ponto", () => {
    expect(yearBefore(points.slice(1))).toBeNull();
    expect(yearBefore([])).toBeNull();
  });
});

describe("reachedGoalSince", () => {
  const at = (totals: number[]): RollingPoint[] => totals.map((total, i) => ({ month: shiftMonth("2026-01", i), total }));

  it("é o mês em que a soma passou da meta e não saiu mais de cima dela", () => {
    expect(reachedGoalSince(at([80, 100, 90, 100, 120]), 100)).toBe("2026-04");
  });

  it("é nulo quando hoje ainda está abaixo", () => {
    expect(reachedGoalSince(at([100, 120, 90]), 100)).toBeNull();
    expect(reachedGoalSince([], 100)).toBeNull();
  });

  it("vale desde o primeiro ponto quando sempre esteve acima", () => {
    expect(reachedGoalSince(at([100, 130]), 100)).toBe("2026-01");
  });
});
