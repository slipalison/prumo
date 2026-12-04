import { describe, expect, it } from "vitest";
import { createMoney } from "./money";

import { sampleAssumptions, sampleDefaults, sampleScenarios } from "../test/objectivesHandlers";
import {
  listedName,
  assumptionLines,
  baseText,
  formatDuration,
  formatMonth,
  inflationSourceText,
  objectiveName,
  percentToField,
  premiseRows,
  projectionText,
  rangeText,
  returnDefaultText,
  returnSourceText,
  shortDate,
  targetText,
} from "./objectives";

/** O texto com o espaço sem quebra do R$ trocado por um espaço comum. */
const plainText = (text: string) => text.replaceAll(" ", " ");

describe("lib/objectives", () => {
  it("escreve o mês estimado como mês/ano", () => {
    expect(formatMonth("2031-03")).toBe("mar/2031");
    expect(formatMonth("2026-12")).toBe("dez/2026");
    expect(formatMonth("2031-13")).toBe("");
    expect(formatMonth("depois")).toBe("");
    expect(formatMonth(null)).toBe("");
  });

  it("escreve a duração em anos e meses, no singular quando é um", () => {
    expect(formatDuration(1)).toBe("1 mês");
    expect(formatDuration(2)).toBe("2 meses");
    expect(formatDuration(12)).toBe("1 ano");
    expect(formatDuration(13)).toBe("1 ano e 1 mês");
    expect(formatDuration(52)).toBe("4 anos e 4 meses");
    expect(formatDuration(0)).toBe("0 meses");
  });

  it("nomeia o objetivo pelo tipo e pela classe", () => {
    expect(objectiveName({ kind: "net_worth", asset_class: null })).toBe("Patrimônio total");
    expect(objectiveName({ kind: "class_value", asset_class: "us_reits" })).toBe("Valor em REITs");
  });

  it("a frase da projeção cobre os quatro estados", () => {
    const money = createMoney(false);
    expect(projectionText({ state: "reached", months: null, month: null, ceiling: null }, money)).toMatch(/já foi atingida/);
    expect(projectionText({ state: "eta", months: 1, month: "2026-12", ceiling: null }, money)).toMatch(/chega em dez\/2026 \(daqui a 1 mês\)/);
    expect(projectionText({ state: "beyond", months: null, month: null, ceiling: null }, money)).toMatch(/mais de 100 anos/);
    expect(projectionText({ state: "unreachable", months: null, month: null, ceiling: null }, money)).toMatch(/Informe um aporte/);
    expect(baseText({ state: "eta", months: 13, month: "2027-12", ceiling: null }, money)).toBe("Cenário base: a meta chega em dez/2027 (daqui a 1 ano e 1 mês).");
    expect(baseText({ state: "beyond", months: null, month: null, ceiling: null }, money)).toMatch(/^Cenário base: mais de 100 anos/);
    expect(baseText({ state: "reached", months: null, month: null, ceiling: null }, money)).toMatch(/já foi atingida/);
  });

  it("a conta que estaciona abaixo da meta diz onde, em vez de \"mais de 100 anos\"", () => {
    const stalled = { state: "unreachable", months: null, month: null, ceiling: 346601.3 } as const;
    const money = createMoney(false);
    expect(plainText(projectionText(stalled, money))).toBe(
      "Com estas premissas a conta estaciona em R$ 346.601,30, em reais de hoje, abaixo da meta: não chega nunca. Revise o aporte ou as premissas.",
    );
    expect(plainText(baseText(stalled, money))).toBe("Cenário base: a conta estaciona em R$ 346.601,30, em reais de hoje, abaixo da meta. Revise o aporte ou as premissas.");
    expect(plainText(baseText({ ...stalled, ceiling: 410 }, money, true))).toMatch(/estaciona em R\$ 410,00 por mês/);
    expect(baseText(stalled, createMoney(true))).toContain("R$ ••••");
    expect(shortDate(stalled)).toBe("não chega");
  });

  it("a faixa junta o otimista e o pessimista, e diz quando os três coincidem", () => {
    expect(rangeText(sampleScenarios, "nominal")).toBe("Faixa: mar/2030 no otimista, set/2032 no pessimista.");
    expect(rangeText(sampleScenarios, "today")).toBe("Faixa: jan/2031 no otimista, nov/2034 no pessimista.");
    const same = { state: "unreachable", months: null, month: null, ceiling: null } as const;
    const flat = { pessimistic: { nominal: same, today: same }, base: { nominal: same, today: same }, optimistic: { nominal: same, today: same } };
    expect(rangeText(flat, "nominal")).toBe("Nos três cenários: não chega.");
    expect(shortDate({ state: "reached", months: null, month: null, ceiling: null })).toBe("parte acima");
    expect(shortDate({ state: "beyond", months: null, month: null, ceiling: null })).toBe("mais de 100 anos");
  });

  it("nomeia a meta de renda pelo modo e escreve a meta por mês", () => {
    expect(objectiveName({ kind: "monthly_income", asset_class: null, income_mode: "floor" })).toBe("Renda mensal (todo mês)");
    expect(objectiveName({ kind: "monthly_income", asset_class: null, income_mode: "average" })).toBe("Renda mensal (média)");
    expect(targetText({ kind: "monthly_income", target: 500 }, createMoney(false))).toMatch(/R\$\s500,00 por mês/);
    expect(targetText({ kind: "net_worth", target: 500 }, createMoney(true))).toBe("R$ ••••");
  });

  it("as duas premissas principais em frase, com o valor mascarado quando o olho está fechado", () => {
    const assumptions = { ...sampleAssumptions, monthly_contribution: 1200, real_return_percent: 4, return_source: "fallback" } as const;
    const open = assumptionLines(assumptions, createMoney(false));
    expect(open.contribution).toMatch(/R\$\s1\.200,00 por mês, em reais de hoje: a média do dinheiro novo dos últimos 12 meses: compras menos vendas e menos os proventos/);
    expect(assumptionLines({ ...assumptions, reinvest_income: false }, createMoney(false)).contribution).toMatch(/dinheiro novo dos últimos 12 meses: compras menos vendas\.$/);
    expect(open.rate).toBe("Rentabilidade de 4,00% ao ano acima da inflação: o padrão do Prumo, porque ainda não há série da carteira nem CDI.");
    expect(assumptionLines(assumptions, createMoney(true)).contribution).toContain("R$ ••••");
    expect(assumptionLines({ ...assumptions, return_source: "cdi_net" }, createMoney(false)).rate).toMatch(/CDI de hoje menos 15% de IR e a inflação/);
    // Com o Focus no banco, o CDI é o que o mercado espera no último ano publicado, não o de hoje parado.
    expect(assumptionLines({ ...assumptions, return_source: "cdi_focus" }, createMoney(false), 2029).rate).toMatch(
      /o CDI que o Focus do Banco Central espera para o fim de 2029 \(a meta Selic menos 0,10 ponto\) menos 15% de IR e a inflação/,
    );
    expect(returnSourceText("cdi_focus", null)).toMatch(/para o fim do último ano publicado/);
    expect(returnDefaultText("cdi_focus", 2029)).toBe("o CDI que o Focus do Banco Central espera para o fim de 2029 (a meta Selic menos 0,10 ponto) menos 15% de IR e a inflação");
  });

  it("cada premissa da tabela diz o número, a origem e se é sua", () => {
    const rows = premiseRows({ kind: "net_worth" }, sampleAssumptions, createMoney(false), sampleDefaults);
    expect(rows.map((r) => r.id)).toEqual(["contribution", "return", "inflation", "reinvest", "yield", "spread"]);
    expect(rows.find((r) => r.id === "inflation")?.source).toBe(
      "o IPCA esperado pelo Focus do Banco Central de 2027 a 2030, pesquisa de 19/11/2026",
    );
    expect(rows.find((r) => r.id === "spread")?.value).toBe("2 pontos ao ano para cada lado");
    expect(rows.find((r) => r.id === "spread")?.source).toBe("o padrão, na rentabilidade real");
    const income = premiseRows(
      { kind: "monthly_income" },
      {
        ...sampleAssumptions,
        income_growth_source: "informed",
        income_growth_percent: 1.5,
        income_yield_source: "informed",
        scenario_spread_percent: 1,
        spread_source: "informed",
      },
      createMoney(false),
      null,
    );
    expect(income.map((r) => r.id)).toEqual(["contribution", "inflation", "reinvest", "growth", "yield", "spread"]);
    expect(income.find((r) => r.id === "growth")).toMatchObject({ informed: true, value: "1,50% ao ano, acima da inflação" });
    expect(income.find((r) => r.id === "yield")?.source).toBe("informado por você");
    expect(income.find((r) => r.id === "spread")).toMatchObject({
      value: "1 ponto ao ano para cada lado",
      source: "informado por você, no crescimento dos proventos",
    });
  });

  it("a origem da inflação cobre as quatro fontes", () => {
    expect(inflationSourceText("informed", null)).toBe("informada por você");
    expect(inflationSourceText("focus", null)).toBe("o IPCA esperado pelo Focus do Banco Central");
    expect(inflationSourceText("focus", { inflation_years: [2027, 2027], focus: null })).toBe(
      "o IPCA esperado pelo Focus do Banco Central para 2027",
    );
    expect(inflationSourceText("ipca_12m", null)).toMatch(/últimos 12 meses/);
    expect(inflationSourceText("target", null)).toMatch(/meta de inflação \(3%\)/);
  });

  it("o campo de rentabilidade usa vírgula", () => {
    expect(percentToField(12.5)).toBe("12,5");
    expect(percentToField(8)).toBe("8");
    expect(percentToField(null)).toBe("");
  });
});

describe("listedName: degraus do mesmo tipo numa lista", () => {
  const money = createMoney(false);
  const a = { id: "a", kind: "monthly_income" as const, asset_class: null, income_mode: "average" as const, target: 500 };
  const b = { ...a, id: "b", target: 1000 };
  const floor = { ...a, id: "c", income_mode: "floor" as const };
  it("com outro de mesmo nome, a meta vai junto; sozinho, só o nome", () => {
    expect(listedName(a, [a, b, floor], money).replaceAll(" ", " ")).toBe("Renda mensal (média) · R$ 500,00 por mês");
    expect(listedName(floor, [a, b, floor], money)).toBe("Renda mensal (todo mês)");
    expect(listedName(a, [a], money)).toBe("Renda mensal (média)");
  });
  it("a meta de renda já coberta pela previsão não diz que foi atingida", async () => {
    const { projectionText } = await import("./objectives");
    const reached = { state: "reached" as const, months: null, month: null, ceiling: null };
    expect(projectionText(reached, money, true)).toBe("Pela previsão, os ativos de hoje pagariam a meta; o objetivo é marcado quando o recebido chegar lá.");
    expect(projectionText(reached, money)).toBe("A meta já foi atingida.");
  });
});
