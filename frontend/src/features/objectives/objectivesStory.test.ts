import { describe, expect, it } from "vitest";
import type { CurvePoint, Projection, Scenarios } from "../../api/objectivesTypes";
import { createMoney, MASK_BRL } from "../../lib/money";
import { sampleAssumptions } from "../../test/objectivesHandlers";
import { crossingPoint, curveSummary, dateRows, labelLayout, otherValue, premiseSummary } from "./objectivesStory";

/** Pontos FICTÍCIOS nos meses pedidos (só o mês importa para o cruzamento). */
function points(months: number[]): CurvePoint[] {
  return months.map((m) => ({ months: m, month: "", low: 0, base: 0, high: 0, low_today: 0, base_today: 0, high_today: 0 }));
}

const eta = (months: number, month: string): Projection => ({ state: "eta", months, month, ceiling: null });
const none = (state: Projection["state"]): Projection => ({ state, months: null, month: null, ceiling: null });

function scenarios(optimistic: Projection, base: Projection, pessimistic: Projection, today: Projection): Scenarios {
  return {
    optimistic: { nominal: optimistic, today: optimistic },
    base: { nominal: base, today },
    pessimistic: { nominal: pessimistic, today: pessimistic },
  };
}

describe("crossingPoint", () => {
  it("põe a data do base na escala dos pontos, com o mês escrito", () => {
    // Pontos de 12 em 12 meses: o mês 30 fica no meio entre o 2º e o 3º intervalo.
    const crossing = crossingPoint(points([0, 12, 24, 36, 48]), eta(30, "2029-05"));
    expect(crossing?.month).toBe("mai/2029");
    expect(crossing?.fraction).toBeCloseTo(2.5 / 4);
  });

  it("acerta o ponto exato e o último ponto (o fim da curva não é múltiplo do passo)", () => {
    expect(crossingPoint(points([0, 12, 24]), eta(12, "2027-11"))?.fraction).toBeCloseTo(0.5);
    expect(crossingPoint(points([0, 12, 24, 30]), eta(30, "2029-05"))?.fraction).toBeCloseTo(1);
    expect(crossingPoint(points([0, 12, 24]), eta(0, "2026-11"))?.fraction).toBe(0);
  });

  it("sem data ou fora da curva, sem ponto", () => {
    const curve = points([0, 12, 24]);
    expect(crossingPoint(curve, null)).toBeNull();
    expect(crossingPoint(curve, none("reached"))).toBeNull();
    expect(crossingPoint(curve, none("beyond"))).toBeNull();
    expect(crossingPoint(curve, none("unreachable"))).toBeNull();
    expect(crossingPoint(curve, eta(40, "2030-03"))).toBeNull();
    expect(crossingPoint(points([0]), eta(0, "2026-11"))).toBeNull();
    expect(crossingPoint(curve, { state: "eta", months: 12, month: null, ceiling: null })).toBeNull();
  });
});

describe("labelLayout", () => {
  it("a data fica do lado em que a linha do base não passa", () => {
    expect(labelLayout({ fraction: 0.7, month: "" }, false)).toEqual({ crossing: "above-left", target: "start-above" });
    expect(labelLayout({ fraction: 0.3, month: "" }, false)).toEqual({ crossing: "below-right", target: "start-above" });
  });

  it("o nome da meta sai do caminho do ponto e da curva", () => {
    expect(labelLayout({ fraction: 0.1, month: "" }, false).target).toBe("end-above");
    expect(labelLayout(null, true).target).toBe("start-below");
    expect(labelLayout(null, false)).toEqual({ crossing: "above-left", target: "start-above" });
  });
});

describe("dateRows", () => {
  it("em reais de hoje (o título): o otimista, o pessimista e a data da época ao lado, cada um numa linha curta", () => {
    const rows = dateRows(scenarios(eta(40, "2030-03"), eta(52, "2031-03"), eta(70, "2032-09"), eta(66, "2032-05")));
    expect(rows).toEqual([
      { id: "optimistic", label: "Otimista", value: "mar/2030" },
      { id: "pessimistic", label: "Pessimista", value: "set/2032" },
      { id: "other", label: "Em reais da época", value: "mar/2031 no base" },
    ]);
  });

  it("na leitura da época, a outra linha é a de reais de hoje", () => {
    const rows = dateRows(scenarios(eta(40, "2030-03"), eta(52, "2031-03"), eta(70, "2032-09"), eta(66, "2032-05")), "nominal");
    expect(rows.at(-1)).toEqual({ id: "other", label: "Em reais de hoje", value: "mai/2032 no base" });
  });

  it("os dois cenários no mesmo mês viram uma linha só", () => {
    const rows = dateRows(scenarios(eta(5, "2027-04"), eta(5, "2027-04"), eta(5, "2027-04"), eta(5, "2027-04")));
    expect(rows.map((row) => `${row.label}: ${row.value}`)).toEqual(["Otimista e pessimista: abr/2027", "Em reais da época: abr/2027 no base"]);
  });

  it("sem data, diz por quê", () => {
    expect(otherValue(none("beyond"))).toBe("mais de 100 anos");
    expect(otherValue(none("unreachable"))).toBe("não chega");
  });
});

describe("curveSummary", () => {
  const numbers = { name: "Patrimônio total", reading: "em reais da época", target: "R$ 1 mi", start: "R$ 250 mil", end: "R$ 1,3 mi", endMonth: "set/2033", low: "R$ 1 mi", high: "R$ 1,6 mi" };

  it("começa pela conclusão: quando o base chega à meta", () => {
    expect(curveSummary({ ...numbers, projection: eta(52, "2031-03"), crossing: { fraction: 0.6, month: "mar/2031" } })).toBe(
      "Patrimônio total, em reais da época: no cenário base, a meta de R$ 1 mi chega em mar/2031. A curva vai de R$ 250 mil hoje a R$ 1,3 mi em set/2033, entre R$ 1 mi e R$ 1,6 mi nos outros cenários.",
    );
  });

  it("sem cruzamento, diz por quê", () => {
    expect(curveSummary({ ...numbers, projection: none("reached"), crossing: null })).toContain("a curva já parte da meta de R$ 1 mi");
    expect(curveSummary({ ...numbers, projection: none("beyond"), crossing: null })).toContain("não chega à meta de R$ 1 mi no período do gráfico");
  });
});

describe("premiseSummary", () => {
  const nb = (text: string) => text.replaceAll(" ", " ");

  it("no patrimônio: o aporte, a rentabilidade acima da inflação, os proventos e a inflação", () => {
    expect(nb(premiseSummary({ kind: "net_worth" }, sampleAssumptions, createMoney(false)))).toBe(
      "R$ 2.400,00 por mês · 5,10% ao ano acima da inflação · proventos reinvestidos · inflação de 4,25% ao ano",
    );
  });

  it("proventos retirados e rentabilidade negativa dizem isso, com o sinal", () => {
    const text = premiseSummary({ kind: "class_value" }, { ...sampleAssumptions, reinvest_income: false, real_return_percent: -1.5 }, createMoney(false));
    expect(nb(text)).toBe("R$ 2.400,00 por mês · −1,50% ao ano acima da inflação · proventos retirados todo mês · inflação de 4,25% ao ano");
  });

  it("na renda: o crescimento dos proventos no lugar da rentabilidade", () => {
    const text = premiseSummary({ kind: "monthly_income" }, { ...sampleAssumptions, income_growth_percent: 1 }, createMoney(false));
    expect(nb(text)).toBe("R$ 2.400,00 por mês · proventos reinvestidos, crescendo 1,00% ao ano acima da inflação · inflação de 4,25% ao ano");
  });

  it("com o olho fechado, o aporte vira máscara e os percentuais ficam", () => {
    const text = premiseSummary({ kind: "net_worth" }, sampleAssumptions, createMoney(true));
    expect(text).toBe(`${MASK_BRL} por mês · 5,10% ao ano acima da inflação · proventos reinvestidos · inflação de 4,25% ao ano`);
  });
});
