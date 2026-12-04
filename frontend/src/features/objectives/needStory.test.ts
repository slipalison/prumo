import { describe, expect, it } from "vitest";
import type { Projection, Required } from "../../api/objectivesTypes";
import { createMoney, MASK_BRL } from "../../lib/money";
import {
  etaAt,
  needWithoutDeadline,
  sampleAssumptions,
  sampleCurve,
  sampleIncomeObjective,
  sampleNeed,
  sampleObjective,
  sampleScenarios,
} from "../../test/objectivesHandlers";
import { ADVICE } from "../../test/riskPages";
import {
  arrivesInTime,
  contributionTitle,
  coveredText,
  currentMonth,
  deadlineError,
  deadlinePoint,
  deadlineRelation,
  factorLabel,
  missingStory,
  monthNumber,
  needText,
  pageSummary,
  premiseWarnings,
  rateText,
  reasonText,
  requiredValue,
  scenarioRows,
  sensitivityTitle,
  whenText,
} from "./needStory";

const money = createMoney(false);
const masked = createMoney(true);
/** O espaço do R$ do `Intl` é o inquebrável; o texto esperado usa o comum. */
const nb = (text: string | null) => (text ?? "").replaceAll(/\s/g, " ");
const none = (state: Projection["state"]): Projection => ({ state, months: null, month: null, ceiling: null });
const ok = (amount: number, alreadyEnough = false): Required => ({ amount, already_enough: alreadyEnough, reason: null });

describe("meses e prazo", () => {
  it("lê o mês e recusa o que não é mês", () => {
    expect(monthNumber("2034-12")).toBe(2034 * 12 + 11);
    expect(monthNumber("2034-13")).toBeNull();
    expect(monthNumber("2034-1")).toBeNull();
    expect(monthNumber(null)).toBeNull();
  });

  it("o mês de hoje é o do Brasil", () => {
    // 1º de dezembro às 01:00 em UTC ainda é 30 de novembro em São Paulo.
    expect(currentMonth(new Date(Date.UTC(2026, 11, 1, 1)))).toBe("2026-11");
    expect(currentMonth(new Date(Date.UTC(2026, 11, 4, 12)))).toBe("2026-12");
  });

  it("o prazo precisa ser depois do mês de hoje", () => {
    expect(deadlineError("2027-01", "2026-12")).toBeNull();
    expect(deadlineError("2026-12", "2026-12")).toBe("Escolha um mês depois de dez/2026.");
    expect(deadlineError("2020-01", "2026-12")).toBe("Escolha um mês depois de dez/2026.");
    expect(deadlineError("abc", "2026-12")).toBe("Escolha um mês no formato mês/ano.");
  });

  it("diz a distância da data até o prazo", () => {
    expect(deadlineRelation("2039-12", "2034-12")).toBe("5 anos depois do seu prazo");
    expect(deadlineRelation("2034-05", "2034-12")).toBe("7 meses antes do seu prazo");
    expect(deadlineRelation("2034-12", "2034-12")).toBe("no mês do seu prazo");
    expect(deadlineRelation("", "2034-12")).toBeNull();
  });

  it("o título de quando chega cita o prazo; sem prazo ou sem data, a frase de sempre", () => {
    expect(whenText(etaAt("2039-12"), "2034-12", money, false)).toBe("Cenário base: a meta chega em dez/2039, 5 anos depois do seu prazo.");
    expect(whenText(etaAt("2039-12"), null, money, false)).toMatch(/^Cenário base: a meta chega em dez\/2039 \(daqui a/);
    expect(whenText(none("beyond"), "2034-12", money, false)).toBe("Cenário base: mais de 100 anos. Revise o aporte ou as premissas.");
  });

  it("chega a tempo: até o mês do prazo, ou já chegou", () => {
    expect(arrivesInTime(etaAt("2034-12"), "2034-12")).toBe(true);
    expect(arrivesInTime(etaAt("2035-01"), "2034-12")).toBe(false);
    expect(arrivesInTime(none("reached"), "2034-12")).toBe(true);
    expect(arrivesInTime(none("unreachable"), "2034-12")).toBe(false);
  });

  it("o traço do prazo cai na escala da curva; fora dela, sem traço", () => {
    const points = sampleCurve().points; // de nov/2026, 82 meses
    expect(deadlinePoint(points, "2032-11")?.fraction).toBeCloseTo(6 / 7);
    expect(deadlinePoint(points, "2032-11")?.month).toBe("nov/2032");
    expect(deadlinePoint(points, "2040-01")).toBeNull();
    expect(deadlinePoint(points, null)).toBeNull();
    expect(deadlinePoint([], "2032-11")).toBeNull();
  });
});

describe("pageSummary", () => {
  const timed = (deadline: string) => sampleObjective({ id: deadline, target_date: deadline });

  it("sem prazo, convida a escolher um", () => {
    expect(pageSummary([sampleObjective()])).toMatch(/^Cenários com premissas à vista, não promessa\. Com um prazo/);
  });

  it("um objetivo com prazo: chega ou não chega a tempo", () => {
    // O base em reais de hoje chega em mai/2032.
    expect(pageSummary([timed("2032-05")])).toBe("Com o aporte de hoje, o objetivo com prazo chega a tempo no cenário base.");
    expect(pageSummary([timed("2032-04")])).toBe("Com o aporte de hoje, o objetivo com prazo não chega a tempo no cenário base.");
  });

  it("vários: quantos chegam, e o concluído não conta", () => {
    const done = sampleObjective({ id: "x", status: "achieved", target_date: "2030-01" });
    expect(pageSummary([timed("2033-01"), timed("2031-01"), done])).toBe(
      "Com o aporte de hoje, 1 de 2 objetivos com prazo chega a tempo no cenário base.",
    );
    expect(pageSummary([timed("2033-01"), timed("2034-01")])).toBe("Com o aporte de hoje, 2 de 2 objetivos com prazo chegam a tempo no cenário base.");
  });
});

describe("needText", () => {
  it("pede mais que a premissa: o valor e a diferença", () => {
    expect(nb(needText(sampleNeed(), money))).toBe(
      "Para chegar em dez/2034, a conta pede R$ 5.335,64 por mês no cenário base: R$ 2.935,64 a mais que a premissa.",
    );
  });

  it("acima de 3 vezes, quantas vezes o aporte médio (ou o informado)", () => {
    const heavy = sampleNeed({ times_average: 4.2 });
    expect(nb(needText(heavy, money))).toBe("Para chegar em dez/2034, a conta pede R$ 5.335,64 por mês no cenário base: 4,2 vezes o seu aporte médio.");
    const informed = { ...heavy, assumptions: { ...sampleAssumptions, contribution_source: "informed" as const } };
    expect(needText(informed, money)).toMatch(/4,2 vezes o seu aporte\.$/);
  });

  it("já basta e chega sem aporte novo", () => {
    const enough = sampleNeed();
    if (enough.required_contribution) enough.required_contribution.base.today = ok(1900, true);
    expect(nb(needText(enough, money))).toBe(
      "O aporte de hoje já basta para dez/2034: a conta pede R$ 1.900,00 por mês no cenário base, R$ 500,00 a menos que a premissa.",
    );
    if (enough.required_contribution) enough.required_contribution.base.today = ok(0, true);
    expect(needText(enough, money)).toBe("No cenário base, a meta chega em dez/2034 sem aporte novo.");
  });

  it("sem conta, diz o motivo; sem prazo, nada", () => {
    const stuck = sampleNeed();
    if (stuck.required_contribution) stuck.required_contribution.base.today = { amount: null, already_enough: false, reason: "no_yield" };
    expect(needText(stuck, money)).toBe(
      "Sem conta para este prazo: nenhum ativo da carteira pagou proventos em 12 meses, então o dinheiro novo não rende renda na conta.",
    );
    expect(needText(needWithoutDeadline(), money)).toBeNull();
  });

  it("com o olho fechado, nenhum valor", () => {
    expect(needText(sampleNeed(), masked)).toBe(`Para chegar em dez/2034, a conta pede ${MASK_BRL} por mês no cenário base: ${MASK_BRL} a mais que a premissa.`);
  });

  it("cada motivo em frase", () => {
    expect(reasonText("no_yield", { income_yield_source: "informed" })).toMatch(/0% ao ano/);
    expect(reasonText("uncovered_month", { income_yield_source: "measured" })).toMatch(/todos os meses/);
    expect(reasonText("out_of_reach", { income_yield_source: "measured" })).toMatch(/limite/);
  });
});

describe("scenarioRows", () => {
  it("os três cenários com a taxa, e a leitura da época no base", () => {
    const rows = scenarioRows(sampleNeed(), money).map((r) => `${r.label} · ${nb(r.value)}`);
    expect(rows).toEqual([
      "Otimista (7,10% ao ano) · R$ 4.447,72",
      "Base (5,10%) · R$ 5.335,64",
      "Pessimista (3,10%) · R$ 6.269,20",
      "Em reais da época (a meta como número fixo) · R$ 3.290,93 no base",
    ]);
  });

  it("na renda, a taxa é o crescimento dos proventos; sem prazo, nenhuma linha", () => {
    const income = sampleNeed({ measure: "income_average", assumptions: { ...sampleAssumptions, income_growth_percent: 1 } });
    expect(scenarioRows(income, money)[0]?.label).toBe("Otimista (proventos crescendo 3,00% ao ano)");
    expect(scenarioRows(needWithoutDeadline(), money)).toEqual([]);
  });

  it("um aporte: valor, sem aporte novo ou sem conta", () => {
    expect(nb(requiredValue(ok(10), money))).toBe("R$ 10,00");
    expect(requiredValue(ok(0), money)).toBe("sem aporte novo");
    expect(requiredValue({ amount: null, already_enough: false, reason: "out_of_reach" }, money)).toBe("sem conta");
  });
});

describe("as tabelas e se", () => {
  it("o título da rentabilidade vai da taxa mais baixa à mais alta", () => {
    const need = sampleNeed();
    expect(sensitivityTitle("real_return", need.sensitivity.rows)).toBe(
      "Entre 0% e 8% ao ano acima da inflação, a meta chega entre abr/2037 e jan/2053.",
    );
    const rows = need.sensitivity.rows.map((r) => ({ ...r, eta: etaAt("2040-01") }));
    expect(sensitivityTitle("income_yield", rows)).toBe("Entre 0% e 8% ao ano de rendimento do dinheiro novo, a meta chega em jan/2040.");
    const row = (rate: number, eta: Projection) => ({ rate_percent: rate, premise: false, required_contribution: null, eta, capital: null });
    const ends = [row(0, none("unreachable")), row(2, etaAt("2040-01"))];
    expect(sensitivityTitle("real_return", ends)).toBe("Entre 0% e 2% ao ano acima da inflação, a meta fica em jan/2040 com a maior taxa e não chega com a menor.");
    expect(sensitivityTitle("real_return", [])).toBe("");
  });

  it("o título do aporte: o que o dobro faz com a data", () => {
    const rows = sampleNeed().months_by_contribution;
    expect(contributionTitle(rows)).toBe("Com o dobro do aporte de hoje, a meta chega em ago/2035, 4 anos e 4 meses antes.");
    expect(contributionTitle(rows.map((r) => ({ ...r, monthly_contribution: 0 })))).toBe(
      "Com aporte zero nas premissas, mudar o aporte não muda a data.",
    );
    expect(contributionTitle(rows.map((r) => ({ ...r, eta: r.factor === 2 ? none("beyond") : r.eta })))).toBe(
      "Com o dobro do aporte de hoje, a conta leva mais de 100 anos.",
    );
    expect(contributionTitle(rows.map((r) => ({ ...r, eta: r.factor === 2 ? none("unreachable") : r.eta })))).toMatch(/não chega à meta\.$/);
    expect(contributionTitle(rows.map((r) => ({ ...r, eta: none("reached") })))).toBe("A meta já foi atingida, com qualquer aporte.");
    expect(contributionTitle(rows.map((r) => ({ ...r, eta: r.factor === 1 ? none("beyond") : r.eta })))).toBe(
      "Com o dobro do aporte de hoje, a meta chega em ago/2035.",
    );
    expect(contributionTitle([])).toBe("");
  });

  it("os nomes das linhas e as taxas", () => {
    expect([0.5, 1, 1.5, 2].map(factorLabel)).toEqual(["metade", "o de hoje", "1,5 vez", "o dobro"]);
    expect(rateText(0)).toBe("0%");
    expect(rateText(5.1)).toBe("5,10%");
  });
});

describe("quanto falta", () => {
  it("patrimônio: o número grande em reais de hoje", () => {
    const story = missingStory(sampleObjective(), money);
    expect(story.lead).toBe("Faltam");
    expect(nb(story.amount)).toBe("R$ 750.000,00");
    expect(story.note).toBe("em reais de hoje");
  });

  it("renda média: os 12 meses com o nome e o recebido ao lado", () => {
    const story = missingStory(sampleIncomeObjective(), money);
    expect(nb(story.lead)).toBe("Faltam R$ 1.354,17 por mês, se repetir os 12 meses");
    expect(story.rows.map((r) => `${r.label} · ${nb(r.value)}`)).toEqual(["Pelo recebido nos 12 meses fechados · faltam R$ 1.598,00"]);
  });

  it("renda todo mês: o menor mês, os meses que chegam e os que ficam abaixo, com valor", () => {
    const months = [380, 310, 520, 450, 330, 560, 470, 340, 590, 480, 350, 620];
    const floor = sampleIncomeObjective({ income_mode: "floor", target: 500, missing: 190, income_months: months, income_received_closed: null });
    const story = missingStory(floor, money);
    expect(nb(story.lead)).toBe("Faltam R$ 190,00 no menor mês");
    expect(nb(story.note)).toBe("fev é o menor mês: R$ 310,00, se repetir os 12 meses");
    expect(story.rows.map((r) => `${nb(r.label)} · ${nb(r.value)}`)).toEqual([
      "Meses que chegam a R$ 500,00 · 4 de 12",
      "Abaixo da meta · jan R$ 380,00 · fev R$ 310,00 · abr R$ 450,00 · mai R$ 330,00 · jul R$ 470,00 · ago R$ 340,00 · out R$ 480,00 · nov R$ 350,00",
    ]);
    const empty = missingStory(sampleIncomeObjective({ income_mode: "floor", income_months: null }), money);
    expect(empty.note).toBe("se repetir os 12 meses");
  });

  it("a renda coberta pela conta, com a folga", () => {
    const covered = sampleIncomeObjective({ target: 400, income_capacity_12m: 412.4 });
    expect(nb(coveredText(covered, money))).toBe(
      "Faltam R$ 0,00, se repetir os 12 meses: a carteira já paga a meta, com folga de R$ 12,40. Ela é marcada como concluída quando o recebido chegar lá.",
    );
  });
});

describe("quanto falta pela média de até 5 anos (income_capacity, da frente de Estratégias)", () => {
  const capacity = {
    monthly: 390.83,
    monthly_12m: 423.67,
    floor: 310,
    floor_12m: 330,
    floor_month: 2,
    months: [380, 310, 520, 450, 330, 560, 470, 340, 590, 480, 350, 620],
    months_12m: [400, 330, 540, 470, 350, 580, 490, 360, 610, 500, 370, 640],
    covered_months: 4,
    missing: 109.17,
    missing_12m: 76.33,
    bases_diverge: true,
    stopped: [],
    history_pending: [],
    insufficient_history: [],
    no_data: [],
  };

  it("renda média: o título pela média, os 12 meses e o recebido ao lado", () => {
    const story = missingStory(sampleIncomeObjective({ target: 500, income_received_closed: 402, income_capacity: capacity }), money);
    expect(nb(story.lead)).toBe("Faltam R$ 109,17 por mês");
    expect(story.note).toBe("pela carteira de hoje, na média de até 5 anos");
    expect(story.rows.map((r) => `${r.label} · ${nb(r.value)}`)).toEqual([
      "Se repetir os 12 meses · faltam R$ 76,33",
      "Pelo recebido nos 12 meses fechados · faltam R$ 98,00",
    ]);
  });

  it("renda todo mês: o menor mês e os meses pela média, os 12 meses ao lado", () => {
    const floor = sampleIncomeObjective({ income_mode: "floor", target: 500, income_received_closed: null, income_capacity: { ...capacity, missing: 190 } });
    const story = missingStory(floor, money);
    expect(nb(story.lead)).toBe("Faltam R$ 190,00 no menor mês");
    expect(nb(story.note)).toBe("fev é o menor mês: R$ 310,00, pela média de até 5 anos");
    expect(story.rows.map((r) => r.id)).toEqual(["reaching", "below", "recent"]);
    expect(story.rows[0]?.value).toBe("4 de 12");
  });

  it("coberta pela média: a folga com a base nomeada", () => {
    const covered = sampleIncomeObjective({ target: 378.43, income_capacity: capacity });
    expect(nb(coveredText(covered, money))).toBe(
      "Faltam R$ 0,00 pela média de até 5 anos: a carteira já paga a meta, com folga de R$ 12,40. Ela é marcada como concluída quando o recebido chegar lá.",
    );
  });
});

describe("avisos das premissas", () => {
  it("a rentabilidade medida em 12 meses avisa; a informada, não", () => {
    expect(premiseWarnings(sampleObjective(), sampleAssumptions)[0]).toMatch(/^A rentabilidade de 5,10% foi medida em 12 meses/);
    expect(premiseWarnings(sampleObjective(), { ...sampleAssumptions, return_source: "informed" })).toEqual([]);
  });

  it("na renda: o rendimento do dinheiro novo e a estimativa que falta", () => {
    const income = sampleIncomeObjective();
    expect(premiseWarnings(income, sampleAssumptions)).toEqual([
      "O dinheiro novo rende 7,90% ao ano: o que a carteira de hoje paga sobre o valor dela, se repetir os 12 meses.",
    ]);
    expect(premiseWarnings(income, { ...sampleAssumptions, income_yield_source: "informed", starting_income: 0 })).toEqual([
      "Estimativa de renda indisponível agora: a conta parte de zero.",
    ]);
  });
});

describe("nunca conselho", () => {
  it("nenhuma frase da conta usa palavra banida", () => {
    const need = sampleNeed();
    const texts = [
      needText(need, money),
      needText(sampleNeed({ times_average: 5 }), money),
      ...scenarioRows(need, money).map((r) => `${r.label} ${r.value}`),
      sensitivityTitle("real_return", need.sensitivity.rows),
      contributionTitle(need.months_by_contribution),
      pageSummary([sampleObjective({ target_date: "2030-01", scenarios: sampleScenarios })]),
      pageSummary([sampleObjective()]),
      whenText(etaAt("2039-12"), "2034-12", money, false),
      coveredText(sampleIncomeObjective(), money),
      ...premiseWarnings(sampleIncomeObjective(), { ...sampleAssumptions, starting_income: 0 }),
      ...premiseWarnings(sampleObjective(), sampleAssumptions),
      reasonText("no_yield", { income_yield_source: "informed" }),
      reasonText("no_yield", { income_yield_source: "measured" }),
      reasonText("uncovered_month", { income_yield_source: "measured" }),
      reasonText("out_of_reach", { income_yield_source: "measured" }),
    ];
    for (const text of texts) {
      expect(text).not.toMatch(ADVICE);
      expect(text).not.toMatch(/recomend|vale a pena|garantid|vai render|preço justo|preço-alvo|oportunidade/i);
    }
  });
});
