import { describe, expect, it } from "vitest";
import type { StrategyHeadline } from "../../api/strategyTypes";
import { createMoney } from "../../lib/money";
import { buildStrategies, exampleModel, reachedModel } from "../../test/strategyFake";
import {
  basketOutsideLine,
  deadlineLabel,
  headlineMonths,
  headlineRows,
  monthsShort,
  monthsUntil,
  NO_MORE_CAPITAL,
  pairOutside,
  pairReason,
  pairValueDetail,
  pathFill,
  samePair,
  scaleOf,
  stripCaption,
  timeDetail,
  timeLabel,
  timeMain,
  valueDetail,
  valueLabel,
  valueMain,
} from "./headlineStory";

/*
 * Valor e Tempo (decisão do dono 1, 2026-12-09). FICTÍCIO: a carteira de
 * exemplo do banco falso.
 */

const money = createMoney(false);

const headline = (over: Partial<StrategyHeadline> = {}): StrategyHeadline => ({
  basis: "average",
  capital: 13_645.21,
  monthly: 1500,
  time: { today: { months: 8, date: "2027-08", from: "2027-07", to: "2027-09" }, nominal: { months: 9, date: "2027-09", from: null, to: null } },
  received: { months: 20, date: "2028-08" },
  contributed: 12_000,
  deadline_monthly: 127.17,
  ...over,
});

describe("headlineStory", () => {
  it("renda: o Tempo principal é pelo recebido; a previsão vem menor, com nome", () => {
    const income = { kind: "monthly_income" as const };
    expect(headlineMonths(headline(), income)).toBe(20);
    expect(timeLabel(income)).toBe("Chega pelo recebido");
    expect(timeDetail(headline(), income)).toBe("pelo recebido em ago/2028 · previsão dos ativos em ago/2027");
    expect(timeDetail(headline({ received: null }), income)).toBe("o recebido não chega no horizonte · previsão dos ativos em ago/2027");
    expect(timeDetail(headline({ received: null, time: null }), income)).toBe("o recebido não chega no horizonte");
  });

  it("valor: o Tempo é a previsão com o aporte de hoje, com a faixa", () => {
    const worth = { kind: "net_worth" as const };
    expect(headlineMonths(headline(), worth)).toBe(8);
    expect(timeLabel(worth)).toBe("Chega aportando o de hoje");
    expect(timeDetail(headline(), worth)).toBe("ago/2027 · faixa jul/2027 a set/2027");
    expect(timeDetail(headline({ time: null }), worth)).toBe("não chega no horizonte");
    // O pessimista que não chega em 100 anos vem null (contrato da frente A): a frase diz.
    const far = { months: 8, date: "2027-08", from: "2027-07", to: null };
    expect(timeDetail(headline({ time: { today: far, nominal: far } }), worth)).toBe("ago/2027 · faixa a partir de jul/2027; o pessimista não chega em 100 anos");
    const none = { ...far, from: null };
    expect(timeDetail(headline({ time: { today: none, nominal: none } }), worth)).toBe("ago/2027");
  });

  it("o nome do Valor por tipo de objetivo, e o detalhe só mostra a outra base na renda", () => {
    expect(valueLabel({ kind: "monthly_income", asset_class: null })).toBe("Capital para a meta");
    expect(valueLabel({ kind: "net_worth", asset_class: null })).toBe("Falta investir");
    expect(valueLabel({ kind: "class_value", asset_class: "br_reits" })).toBe("Capital até FIIs chegar à meta");
    expect(valueDetail({ capital_12m: 8807.12 }, { kind: "monthly_income" }, money)).toMatch(/^12 meses: R\$\s8\.807,12$/);
    expect(valueDetail({ capital_12m: 8807.12 }, { kind: "net_worth" }, money)).toBe("à vista");
  });

  it("o aporte até o prazo só existe com prazo que não passou", () => {
    expect(deadlineLabel({ deadline: "2029-12", deadline_passed: false })).toBe("Aporte por mês até dez/2029");
    expect(deadlineLabel({ deadline: null, deadline_passed: false })).toBeNull();
    expect(deadlineLabel({ deadline: "2026-10", deadline_passed: true })).toBeNull();
  });

  it("durações curtas, escala comum e meses até uma data", () => {
    expect(monthsShort(8)).toBe("8 meses");
    expect(monthsShort(1)).toBe("1 mês");
    expect(monthsShort(33)).toBe("2 anos e 9 meses");
    expect(monthsShort(0)).toBe("já chegou");
    expect(timeMain(null)).toBe("não chega");
    expect(scaleOf(50, 200)).toBe(0.25);
    expect(scaleOf(300, 200)).toBe(1);
    expect(scaleOf(null, 200)).toBe(0);
    expect(scaleOf(10, 0)).toBe(0);
    expect(monthsUntil("2026-12", "2028-02")).toBe(14);
  });

  it("a cor do caminho: a da carteira, a da classe, listras nas várias", () => {
    expect(pathFill({ kind: "balanced" })).toBe("var(--series-portfolio)");
    expect(pathFill({ kind: "directed", classes: [{ asset_class: "br_reits", share: 100 }] })).toBe("var(--c-br_reits)");
    expect(
      pathFill({
        kind: "basket",
        classes: [
          { asset_class: "br_stocks", share: 50 },
          { asset_class: "br_reits", share: 50 },
        ],
      }),
    ).toBe("repeating-linear-gradient(135deg, var(--c-br_stocks) 0px 6px, var(--c-br_reits) 6px 12px)");
  });

  it("decisão 1, renda: uma linha por caminho, e quem não fecha leva o motivo", () => {
    const data = buildStrategies(exampleModel(), { deadline: null, mix: null });
    expect(samePair(data)).toBeNull();
    const rows = headlineRows(data);
    expect(rows).toHaveLength(data.strategies.length);
    const fixed = rows.find((r) => r.entry.id === "directed:fixed_income");
    expect(fixed && "reason" in fixed ? fixed.reason : null).toBe("a classe não paga proventos");
    expect(stripCaption(data, money)).toMatch(/^Capital à vista pela média de até 5 anos; o tempo conta pelo recebido \(12 meses fechados\), aportando R\$\s1\.500,00 por mês\./);
  });

  it("decisão 1, patrimônio: o mesmo capital e o mesmo prazo em todo caminho viram um par só, com o motivo", () => {
    const data = buildStrategies(exampleModel({ kind: "net_worth", income_mode: null, target: 1_000_000, monthly_contribution: 2400 }), { deadline: null, mix: null });
    const pair = samePair(data);
    expect(pair?.count).toBe(data.strategies.length);
    expect(pair?.headline.capital).toBe(900_000);
    expect(pairReason(data, pair?.count ?? 0)).toBe(
      "Iguais nos 5 caminhos: a conta usa a rentabilidade das suas premissas (5,10% ao ano acima da inflação), não a dos ativos. Os caminhos mudam a renda, a meta da carteira e a concentração.",
    );
    expect(pairReason({ sensitivity: [] }, 3)).toMatch(/^Iguais nos 3 caminhos: a conta usa a rentabilidade das suas premissas, não a dos ativos\./);
  });

  it("I1, renda já coberta pela previsão: o par uma vez só, com quem não paga fora da conta e o motivo certo", () => {
    const data = buildStrategies(reachedModel(), { deadline: null, mix: null });
    const pair = samePair(data);
    // Cripto e Renda Fixa não pagam: não fecham, e o par vale para os 4 caminhos de renda.
    expect(pair?.count).toBe(4);
    expect(pair?.headline.capital).toBe(0);
    expect(valueMain(0, money)).toBe(NO_MORE_CAPITAL);
    expect(pair ? pairValueDetail(pair.headline) : null).toBe("a previsão dos ativos de hoje já cobre a meta");
    expect(pairReason(data, pair?.count ?? 0, pair?.headline ?? null)).toBe(
      "Iguais nos 4 caminhos: a previsão dos ativos de hoje já cobre a meta, e o recebido chega em mai/2027 de qualquer jeito. Os caminhos mudam a renda pelos 12 meses, a meta da carteira e a concentração.",
    );
    expect(pairOutside(data)).toBe("Fora da conta deste objetivo: Direcionado a Criptomoedas e Direcionado a Renda Fixa (a classe não paga proventos).");
    expect(pairOutside(buildStrategies(exampleModel({ kind: "net_worth", income_mode: null, target: 1_000_000 }), { deadline: null, mix: null }))).toBeNull();
  });

  it("C2: a linha da cesta conta quem fica fora da carteira, e some com todos dentro", () => {
    const classes = [{ asset_class: "br_stocks" as const, share: 100 }];
    expect(basketOutsideLine({ members: 10, outside: 10, classes })).toBe(
      "Conta com 10 membros fora da sua carteira: no Aportar, só os da carteira recebem (hoje, nenhum). Estude e responda as perguntas de cada um antes de qualquer aporte.",
    );
    expect(basketOutsideLine({ members: 5, outside: 1, classes })).toBe(
      "Conta com 1 membro fora da sua carteira: no Aportar, só os da carteira recebem (hoje, 4). Estude e responda as perguntas dele antes de qualquer aporte.",
    );
    expect(basketOutsideLine({ members: 5, outside: 0, classes })).toBeNull();
    expect(basketOutsideLine(undefined)).toBeNull();
  });

  it("valor numa classe: os capitais diferem, e a faixa fica por caminho", () => {
    const data = buildStrategies(exampleModel({ kind: "class_value", income_mode: null, asset_class: "br_reits", target: 200_000, monthly_contribution: 800 }), {
      deadline: null,
      mix: null,
    });
    expect(samePair(data)).toBeNull();
  });
});
