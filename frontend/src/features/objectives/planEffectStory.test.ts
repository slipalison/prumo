import { describe, expect, it } from "vitest";
import type { ObjectiveEffect } from "../../api/strategyTypes";
import { createMoney } from "../../lib/money";
import { sampleIncomeObjective } from "../../test/objectivesHandlers";
import { effectLines, receivedLine } from "./planEffectStory";

/*
 * "Seus objetivos" no Aportar: na renda, o objetivo conta pelo recebido, e a
 * previsão vem no condicional e com o nome (decisão do dono, 2026-12-04;
 * revisão do designer, C1 e I10). FICTÍCIO.
 */

const money = createMoney(false);
/** O real formatado leva espaço sem quebra depois do "R$". */
const nb = (text: string) => text.replaceAll("R$ ", "R$\u00a0");

const reached = { state: "reached" as const, months: null, month: null, ceiling: null };
const eta = (month: string) => ({ state: "eta" as const, months: 6, month, ceiling: null });

const income = (overrides: Partial<ObjectiveEffect> = {}): ObjectiveEffect => ({
  objective_id: "g-1",
  kind: "monthly_income",
  income_mode: "average",
  asset_class: null,
  target: 7000,
  before: 7600,
  after: 7612,
  missing_after: 0,
  before_12m: 6750,
  after_12m: 6760,
  projection_before: { today: reached, nominal: reached },
  projection_after: { today: reached, nominal: reached },
  ...overrides,
});

/** Abaixo da meta pela previsão: a data de depois do aporte, a de antes e a da época. */
const below = (overrides: Partial<ObjectiveEffect> = {}) =>
  income({
    before: 6000,
    after: 6100,
    missing_after: 900,
    projection_before: { today: eta("2028-01"), nominal: eta("2027-11") },
    projection_after: { today: eta("2027-12"), nominal: eta("2027-10") },
    ...overrides,
  });

describe("Seus objetivos: o recebido", () => {
  it("a fração é a do próprio número que a frase mostra: R$ 402,00 de R$ 500,00 são 80,4%, mesmo com o percentual da estimativa em 82,1% (I10)", () => {
    // O objetivo inteiro, como o Aportar o passa: `percent` é o da faixa, que na base "estimate" vem da previsão.
    const objective = sampleIncomeObjective({ income_mode: "floor", target: 500, missing: 98, income_received_closed: 402, percent: 82.1, basis: "estimate" });
    expect(nb(receivedLine(objective, money))).toBe(
      nb("Pelo recebido, o menor dos 12 meses fechados foi R$ 402,00 de R$ 500,00 (80,4%): faltam R$ 98,00; este aporte entra no recebido quando os ativos comprados pagarem."),
    );
    expect(receivedLine(objective, money)).not.toMatch(/82,1%/);
  });

  it("na média, por mês; sem nada recebido, zero; no recebido já na meta, diz que chegou pelo recebido", () => {
    const base = { income_mode: "average" as const, income_received_closed: 6500, missing: 500, target: 7000 };
    expect(nb(receivedLine(base, money))).toBe(
      nb("Pelo recebido nos 12 meses fechados, R$ 6.500,00 de R$ 7.000,00 por mês (92,9%): faltam R$ 500,00; este aporte entra no recebido quando os ativos comprados pagarem."),
    );
    expect(nb(receivedLine({ ...base, income_received_closed: null, missing: 7000 }, money))).toMatch(/R\$\s0,00 de R\$\s7\.000,00 por mês \(0,0%\): faltam R\$\s7\.000,00/);
    expect(receivedLine({ ...base, income_received_closed: 7100, missing: 0 }, money)).toMatch(/\(101,4%\): o recebido já chegou à meta\.$/);
  });
});

describe("Seus objetivos: a previsão na renda tem nome e fica no condicional", () => {
  it("abaixo da meta: a data é a da previsão dos ativos, com a de antes e a da época, e o objetivo espera o recebido (C1)", () => {
    expect(effectLines(below(), money).at(-1)).toBe(
      "Pela previsão dos ativos, a renda chegaria à meta em dez/2027 (sem este aporte, jan/2028), em reais de hoje; em reais da época, out/2027. O objetivo é marcado quando o recebido nos 12 meses fechados chegar lá.",
    );
    // Sem a data de antes (ou a mesma), sem o parêntese; sem a da época, sem o fim.
    const same = below({ projection_before: { today: eta("2027-12"), nominal: eta("2027-10") }, projection_after: { today: eta("2027-12"), nominal: reached } });
    expect(effectLines(same, money).at(-1)).toBe(
      "Pela previsão dos ativos, a renda chegaria à meta em dez/2027, em reais de hoje. O objetivo é marcado quando o recebido nos 12 meses fechados chegar lá.",
    );
  });

  it("previsão já acima antes do aporte: a folga da previsão e que o objetivo espera o recebido", () => {
    expect(effectLines(income(), money).map(nb)).toEqual(
      [
        "Pela média de até 5 anos, a renda vai de R$ 7.600,00 para R$ 7.612,00 por mês; a carteira pagaria os R$ 7.000,00 antes deste aporte, e a folga da previsão vai a R$ 612,00.",
        "Pelos 12 meses, de R$ 6.750,00 para R$ 6.760,00.",
        "Pela previsão, os ativos de hoje pagariam a meta antes deste aporte. O objetivo é marcado quando o recebido nos 12 meses fechados chegar lá.",
      ].map(nb),
    );
  });

  it("o aporte leva a previsão à meta: nunca diz que a meta é alcançada", () => {
    const lines = effectLines(income({ before: 6900, after: 7010, projection_before: { today: eta("2027-03"), nominal: eta("2027-02") } }), money);
    expect(lines[0]).toMatch(/com este aporte, a carteira pagaria os R\$\s7\.000,00, com folga de R\$\s10,00 na previsão\.$/);
    expect(lines.at(-1)).toBe("Com este aporte, a previsão passa da meta. O objetivo é marcado quando o recebido nos 12 meses fechados chegar lá.");
  });

  it("no todo mês, o menor mês pela previsão e os meses que chegariam, no condicional", () => {
    const floor = effectLines(below({ income_mode: "floor", floor_month: 2, months_reaching_after: 4 }), money);
    expect(floor[0]).toMatch(/^Pela previsão, o menor mês vai de R\$\s6\.000,00 para R\$\s6\.100,00 \(fev\); faltariam R\$\s900,00 dos R\$\s7\.000,00\. 4 de 12 meses chegariam à meta\.$/);
    expect(effectLines(below({ income_mode: "floor", floor_month: null, months_reaching_after: null }), money)[0]).toMatch(
      /^Pela previsão, o menor mês vai de R\$\s6\.000,00 para R\$\s6\.100,00; faltariam R\$\s900,00 dos R\$\s7\.000,00\.$/,
    );
  });

  it("nenhuma frase da renda diz que a meta chega ou que falta pela previsão", () => {
    const cases = [income(), below(), below({ income_mode: "floor", floor_month: 2, months_reaching_after: 4 }), income({ before: 6900, after: 7010, projection_before: { today: eta("2027-03"), nominal: eta("2027-02") } })];
    for (const effect of cases) {
      for (const line of effectLines(effect, money)) {
        expect(line).not.toMatch(/a meta chega|meta é alcançada|já paga|já atingiu|\bfalta\b|\bfaltam\b|\bchegam\b/);
      }
    }
  });
});

describe("Seus objetivos: patrimônio e classe seguem como antes", () => {
  it("a fração da meta com e sem o aporte e a data com aportes assim", () => {
    const value = income({
      kind: "net_worth",
      income_mode: null,
      target: 100_000,
      before: 50_000,
      after: 51_000,
      missing_after: 49_000,
      projection_before: { today: eta("2031-01"), nominal: eta("2030-06") },
      projection_after: { today: eta("2030-12"), nominal: eta("2030-05") },
    });
    expect(effectLines(value, money).map(nb)).toEqual(
      [
        "Com este aporte, você chega a 51,0% da meta de R$ 100.000,00 (hoje, 50,0%).",
        "Com aportes assim, a meta chega em dez/2030 (sem este aporte, jan/2031), em reais de hoje; em reais da época, mai/2030.",
      ].map(nb),
    );
  });

  it("a meta alcançada com o aporte, ou antes dele; sem data, só a fração", () => {
    const value = income({ kind: "net_worth", income_mode: null, target: 100_000, before: 90_000, after: 101_000, projection_before: { today: eta("2027-01"), nominal: eta("2027-01") } });
    expect(effectLines(value, money).at(-1)).toBe("Com este aporte, a meta é alcançada.");
    expect(effectLines({ ...value, projection_before: { today: reached, nominal: reached } }, money).at(-1)).toBe("A conta já estava na meta antes deste aporte.");
    const beyond = { state: "beyond" as const, months: null, month: null, ceiling: null };
    const far = { ...value, after: 95_000, projection_before: { today: beyond, nominal: beyond }, projection_after: { today: beyond, nominal: beyond } };
    expect(effectLines(far, money)).toHaveLength(1);
  });
});
