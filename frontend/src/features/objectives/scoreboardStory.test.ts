import { describe, expect, it } from "vitest";
import { createMoney, MASK_BRL } from "../../lib/money";
import { emptyWindow, sampleBenchmark, sampleWindow } from "../../test/benchmarkHandlers";
import { sampleIncomeCapacity, sampleIncomeObjective, sampleNeed, sampleObjective } from "../../test/objectivesHandlers";
import { indexScore, scoreboardHeading, scoreDeadline, scoreMissing, scoreProgress, scoreTarget, scoreWhen } from "./scoreboardStory";

/* O placar de Objetivos (frente C, 2026-12-09). FICTÍCIO. */

const money = createMoney(false);
/** O real usa espaço que não quebra entre "R$" e o número; aqui, espaço comum para comparar. */
const plain = <T>(value: T): T => JSON.parse(JSON.stringify(value).replaceAll(" ", " ")) as T;

/** Renda com a previsão acima da meta e o recebido abaixo: o caso em que as duas leituras se separam. */
const covered = (overrides = {}) =>
  sampleIncomeObjective({
    missing: 400,
    income_received_closed: 2_600,
    income_capacity: sampleIncomeCapacity({ monthly: 3_200, monthly_12m: 3_100, missing: -200, missing_12m: -100 }),
    ...overrides,
  });

describe("Placar: um objetivo de valor", () => {
  it("quanto falta em reais de hoje, a data do base com a distância do prazo e o andamento da faixa", () => {
    const objective = sampleObjective({ target_date: "2030-12" });
    expect(plain(scoreTarget(objective, money))).toBe("Meta de R$ 1.000.000,00 · prazo dez/2030");
    expect(plain(scoreMissing(objective, money))).toEqual({ figure: "R$ 750.000,00", note: "em reais de hoje" });
    expect(scoreWhen(objective)).toEqual({ figure: "mai/2032", note: "cenário base, 1 ano e 5 meses depois do seu prazo" });
    expect(scoreProgress(objective)).toEqual({ percent: 25, text: "25,0%", note: null });
    expect(plain(scoreTarget(sampleObjective(), money))).toBe("Meta de R$ 1.000.000,00 · sem prazo");
    expect(scoreWhen(sampleObjective())).toEqual({ figure: "mai/2032", note: "cenário base, em reais de hoje" });
  });

  it("para o prazo: o aporte por mês do base em reais de hoje, ou por que não há conta", () => {
    const objective = sampleObjective({ target_date: "2034-12" });
    expect(plain(scoreDeadline(objective, { data: sampleNeed(), failed: false }, money))).toEqual({ figure: "R$ 5.335,64 por mês", note: "até dez/2034, cenário base" });
    expect(scoreDeadline(sampleObjective(), { data: undefined, failed: false }, money)).toEqual({ figure: "sem prazo", note: null });
    expect(scoreDeadline(objective, { data: undefined, failed: false }, money)).toEqual({ figure: "calculando…", note: "até dez/2034" });
    expect(scoreDeadline(objective, { data: undefined, failed: true }, money).figure).toBe("sem conta");
    expect(scoreDeadline(objective, { data: sampleNeed({ deadline_passed: true }), failed: false }, money)).toEqual({ figure: "o prazo passou", note: "era dez/2034" });
    const zero = { amount: 0, already_enough: true, reason: null };
    const none = sampleNeed({ required_contribution: { pessimistic: { today: zero, nominal: zero }, base: { today: zero, nominal: zero }, optimistic: { today: zero, nominal: zero } } });
    expect(scoreDeadline(objective, { data: none, failed: false }, money).figure).toBe("sem aporte novo");
  });
});

describe("Placar: a renda sai do recebido", () => {
  it("quanto falta e o andamento pelo recebido nos 12 meses fechados, mesmo com a faixa na estimativa", () => {
    const objective = sampleIncomeObjective();
    expect(objective.basis).toBe("estimate");
    expect(plain(scoreMissing(objective, money))).toEqual({ figure: "R$ 1.598,00 por mês", note: "pelo recebido nos 12 meses fechados" });
    // 1.402 de 3.000 = 46,7%, e não os 54,9% da estimativa.
    expect(scoreProgress(objective)).toEqual({ percent: (1_402 / 3_000) * 100, text: "46,7%", note: "pelo recebido" });
    const floor = sampleIncomeObjective({ income_mode: "floor", missing: 900, income_received_closed: null });
    expect(plain(scoreMissing(floor, money))).toEqual({ figure: "R$ 900,00 no menor mês", note: "pelo recebido: nada nos 12 meses fechados" });
    expect(scoreProgress(floor).text).toBe("0,0%");
  });

  it("abaixo da meta pela previsão: o recebido não tem data, e a da previsão vem com o nome no próprio número (revisão do designer, I9)", () => {
    expect(scoreWhen(sampleIncomeObjective())).toEqual({
      figure: "Previsão: mai/2032",
      note: "pelos ativos; o recebido chega depois, quando os 12 meses fechados cobrirem a meta",
    });
    expect(scoreWhen(sampleIncomeObjective({ target_date: "2034-12" }))).toEqual({
      figure: "Previsão: mai/2032",
      note: "pelos ativos, 2 anos e 7 meses antes do seu prazo; o recebido chega depois, quando os 12 meses fechados cobrirem a meta",
    });
    // A data nunca aparece sozinha, como se fosse a chegada da meta.
    const beyond = { state: "beyond" as const, months: null, month: null, ceiling: null };
    const far = sampleIncomeObjective({ scenarios: null, projection: beyond });
    expect(scoreWhen(far).figure).toBe("Previsão: mais de 100 anos");
  });

  it("o andamento da renda é a fração do recebido: R$ 402,00 de R$ 500,00 são 80,4%, e não o percentual da estimativa (I10)", () => {
    const objective = sampleIncomeObjective({ target: 500, missing: 98, income_received_closed: 402, percent: 82.1, basis: "estimate" });
    expect(scoreProgress(objective).text).toBe("80,4%");
  });

  it("a previsão cobre a meta e o recebido não: a data é a do recebido; sem ela, espera o recebido; nunca diz que chegou", () => {
    expect(scoreWhen(covered({ received_eta: { month: "2027-08", month_12m: "2027-10" } }))).toEqual({ figure: "ago/2027", note: "pelo recebido, só com os ativos de hoje" });
    expect(scoreWhen(covered({ received_eta: { month: null, month_12m: "2027-10" } }))).toEqual({ figure: "out/2027", note: "pelo recebido, se repetir os 12 meses" });
    const waiting = covered({ received_eta: null });
    expect(scoreWhen(waiting)).toEqual({ figure: "Espera o recebido", note: "a previsão dos ativos de hoje já cobre a meta" });
    const deadline = scoreDeadline(covered({ target_date: "2028-12" }), { data: undefined, failed: false }, money);
    expect(deadline).toEqual({ figure: "sem aporte novo", note: "até dez/2028: a previsão já cobre a meta; falta o recebido" });
    const all = JSON.stringify([scoreWhen(waiting), deadline, scoreMissing(waiting, money), scoreProgress(waiting)]);
    expect(all).not.toMatch(/atingi|chegou|conclu|conquist/i);
  });

  it("olho fechado mascara todo R$", () => {
    const text = JSON.stringify([
      scoreMissing(sampleIncomeObjective(), createMoney(true)),
      scoreTarget(sampleObjective(), createMoney(true)),
      scoreDeadline(sampleObjective({ target_date: "2034-12" }), { data: sampleNeed(), failed: false }, createMoney(true)),
    ]);
    expect(text).not.toMatch(/R\$\s\d/);
    expect(text).toContain(MASK_BRL);
  });
});

describe("Placar: ganhar de um índice", () => {
  it("o placar da janela principal em quanto falta, o empate para frente no prazo e as janelas acima no andamento", () => {
    const score = indexScore(sampleBenchmark());
    expect(score.target).toBe("Alvo de 110% do CDI · janela principal: 12 meses");
    expect(score.missing).toEqual({ figure: "abaixo: −2,16%", note: "nos últimos 12 meses" });
    expect(score.when).toEqual({ figure: "sem data", note: "objetivo de estado, medido por janela" });
    expect(score.deadline).toEqual({ figure: "+15,08%", note: "para empatar em 12 meses" });
    expect(score.progress).toEqual({ figure: "1 de 5 janelas", note: "acima do alvo" });
    expect(score.verdict).toBe("below");
  });

  it("índice sem projeção pública: sem conta para frente, dito; sem placar na janela principal, dito", () => {
    const ibov = indexScore(sampleBenchmark({ index_code: "ibov", index_label: "Ibovespa", rule: "spread", value: 0, windows: [sampleWindow({ catch_up_12m_percent: null, verdict: "above", excess_percent: 5.79 })] }));
    expect(ibov.deadline).toEqual({ figure: "sem conta para frente", note: "não existe projeção pública do Ibovespa" });
    expect(ibov.missing.figure).toBe("acima: +5,79%");
    const empty = indexScore(sampleBenchmark({ windows: [emptyWindow("12m", "short")] }));
    expect(empty.missing).toEqual({ figure: "sem placar", note: "na janela principal" });
    expect(empty.progress).toEqual({ figure: "sem placar", note: null });
  });
});

describe("Placar: o título", () => {
  it("os prazos e os índices numa frase; sem prazo, quantos estão em andamento", () => {
    const timed = sampleObjective({ target_date: "2034-12" });
    expect(scoreboardHeading([timed], [])).toBe("Com o aporte de hoje, o objetivo com prazo chega a tempo no cenário base.");
    expect(scoreboardHeading([sampleObjective(), sampleIncomeObjective()], [sampleBenchmark()])).toBe(
      "2 objetivos em andamento, nenhum com prazo. Contra os índices, a carteira está acima de 0 de 1 alvo nas janelas principais.",
    );
    expect(scoreboardHeading([], [sampleBenchmark()])).toBe("Contra os índices, a carteira está acima de 0 de 1 alvo nas janelas principais.");
  });
});
