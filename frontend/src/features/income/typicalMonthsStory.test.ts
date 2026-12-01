import { describe, expect, it } from "vitest";
import type { TypicalAsset } from "../../api/typicalMonthsTypes";
import { typicalAsset } from "../../test/typicalMonthsHandlers";
import { assetTitle, calendarTitle, TYPICAL_MEASURES, TYPICAL_SCALE, typicalReading, usualCounts, withHistory } from "./typicalMonthsStory";

const monthly = typicalAsset("FICT11", "monthly");
const half = typicalAsset("SEMI3", "half_yearly");
const quarterly = typicalAsset("TRIM4", "quarterly", 0);

describe("usualCounts", () => {
  it("conta, mês a mês, quantos ativos costumam pagar", () => {
    expect(usualCounts([monthly, half])).toEqual([1, 1, 1, 1, 1, 2, 1, 1, 1, 1, 1, 2]);
  });

  it("ativo sem histórico não entra", () => {
    expect(usualCounts([typicalAsset("XPTO3", "pending"), typicalAsset("SEMPAG3", "no_payments")])).toEqual(Array(12).fill(0));
    expect(withHistory([monthly, typicalAsset("XPTO3", "pending")])).toHaveLength(1);
  });
});

describe("calendarTitle", () => {
  it("com todos os meses cobertos, diz o mês que mais ativos reúnem", () => {
    expect(calendarTitle([monthly, half])).toBe("Algum ativo costuma pagar em todos os meses; junho reúne mais: 2 de 2 ativos");
  });

  it("quando o empate é entre meses, fica o primeiro", () => {
    expect(calendarTitle([monthly, typicalAsset("OUTRO11", "monthly", 1)])).toBe("Algum ativo costuma pagar em todos os meses; janeiro reúne mais: 2 de 2 ativos");
  });

  it("com um ativo só, fala do ativo", () => {
    expect(calendarTitle([monthly])).toBe("O ativo costuma pagar em todos os meses");
  });

  it("com meses descobertos, lista quais ficam sem pagamento habitual", () => {
    expect(calendarTitle([half, quarterly])).toBe("Algum ativo costuma pagar em 6 dos 12 meses; ficam 6 meses sem pagamento habitual");
    const onlyHalf: TypicalAsset[] = [half, typicalAsset("SEMI4", "half_yearly")];
    expect(calendarTitle(onlyHalf)).toBe("Algum ativo costuma pagar em 2 dos 12 meses; ficam 10 meses sem pagamento habitual");
  });

  it("até cinco meses descobertos, nomeia todos", () => {
    const sevenMonths = typicalAsset("SETE3", "monthly");
    const months = sevenMonths.months.map((m) => (m.month > 7 ? { ...m, years_paid: 0, typical: null, typical_day: null, last_record_date: null } : m));
    expect(calendarTitle([{ ...sevenMonths, months }])).toBe("O ativo costuma pagar em 7 dos 12 meses; ficam sem pagamento habitual ago, set, out, nov e dez");
  });

  it("sem nenhum ativo com histórico, só diz o que a grade é", () => {
    expect(calendarTitle([])).toBe("Meses em que os ativos costumam pagar");
    expect(calendarTitle([typicalAsset("XPTO3", "pending")])).toBe("Meses em que os ativos costumam pagar");
  });

  it("quando nenhum mês se repete em metade dos anos, diz isso", () => {
    const scattered = typicalAsset("ESPARSO3", "scattered", 5);
    const months = scattered.months.map((m) => ({ ...m, years_paid: Math.min(m.years_paid, 1) }));
    expect(calendarTitle([{ ...scattered, months }])).toBe("Nenhum mês se repete em metade dos anos do ativo");
  });
});

describe("assetTitle", () => {
  it("lista os meses em que costuma pagar", () => {
    expect(assetTitle(half)).toBe("Costuma pagar em jun e dez");
    expect(assetTitle(quarterly)).toBe("Costuma pagar em jan, abr, jul e out");
  });

  it("todos os meses, ou muitos, só conta", () => {
    expect(assetTitle(monthly)).toBe("Costuma pagar todos os meses");
    const nine = { months: monthly.months.map((m) => (m.month > 9 ? { ...m, years_paid: 0 } : m)) };
    expect(assetTitle(nine)).toBe("Costuma pagar em 9 meses do ano");
  });

  it("sem mês que se repita, diz isso", () => {
    expect(assetTitle({ months: monthly.months.map((m) => ({ ...m, years_paid: 1 })) })).toBe("Nenhum mês se repete em metade dos anos");
  });
});

describe("typicalReading (o seu número do calendário típico)", () => {
  it("vários ativos: a média por mês e o mês mais vazio", () => {
    expect(typicalReading([monthly, half, quarterly])).toMatch(/^Em média, [\d,]+ dos 3 ativos costumam pagar em cada mês; o mês mais vazio, [a-zç]+, tem \d\.$/);
  });

  it("todo mês com o mesmo número de ativos", () => {
    expect(typicalReading([monthly, typicalAsset("OUTRO11", "monthly")])).toBe("Todo mês, 2 dos 2 ativos costumam pagar.");
  });

  it("um ativo só: os meses dele, com e sem pausa", () => {
    expect(typicalReading([monthly])).toBe("Todo mês do ano tem pagamento habitual desse ativo.");
    expect(typicalReading([half])).toBe("2 dos 12 meses têm pagamento habitual desse ativo; nos outros 10, o histórico não mostra pagamento que se repita.");
  });

  it("nenhum mês que se repita, e sem dado", () => {
    const irregular = { ...monthly, months: monthly.months.map((m) => ({ ...m, years_paid: 1, years_observed: 5 })) };
    expect(typicalReading([irregular])).toBe("O ativo não tem um mês de pagamento que se repita em metade dos anos.");
    expect(typicalReading([irregular, { ...irregular, symbol: "OUTRO11" }])).toBe("Nenhum dos 2 ativos tem um mês de pagamento que se repita em metade dos anos.");
    expect(typicalReading([])).toBeUndefined();
    expect(typicalReading([typicalAsset("XPTO3", "pending")])).toBeUndefined();
  });

  it("os textos do como ler e o seu número não dão conselho", () => {
    const advice = /\b(compre|venda|barat[oa]s?|car[oa]s?|oportunidade|recomend\w*|você deve|evite|diversifique|saudável|bom|ruim)\b/i;
    for (const text of [TYPICAL_MEASURES, TYPICAL_SCALE, typicalReading([monthly, half]), typicalReading([half])]) expect(text).not.toMatch(advice);
  });
});
