import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { StrategyHeadline } from "../../api/strategyTypes";
import { createMoney, MASK_BRL } from "../../lib/money";
import { sampleIncomeObjective, sampleObjective } from "../../test/objectivesHandlers";
import { timeDetail, timeLabel, valueLabel } from "../strategy/headlineStory";
import { gapText } from "../strategy/strategyStory";
import { buildStrategies, exampleModel, reachedModel } from "../../test/strategyFake";
import { headlineOf, pathCells, pathColumnNotes, pathHeadlineStory, SAME_IN_EVERY_PATH, samePathsPair, type PathHeadlineSource } from "./headline";
import { PathHeadline } from "./PathHeadline";

/*
 * Valor e Tempo do caminho escolhido (decisões do dono, 2026-12-09). O tipo é
 * o oficial (`api/strategyTypes.ts`) e os nomes são os da faixa de
 * Estratégias. FICTÍCIO.
 */

const money = createMoney(false);

/** O real usa espaço que não quebra entre "R$" e o número; aqui, espaço comum para comparar. */
const plain = <T,>(value: T): T => JSON.parse(JSON.stringify(value).replaceAll(" ", " ")) as T;

/** As frases com espaço comum. */
const story = (...args: Parameters<typeof pathHeadlineStory>) => plain(pathHeadlineStory(...args));

const time = {
  today: { months: 44, date: "2030-08", from: "2030-03", to: "2031-02" },
  nominal: { months: 47, date: "2030-11", from: "2030-05", to: "2031-06" },
};

function headline(overrides: Partial<StrategyHeadline> = {}): StrategyHeadline {
  return { basis: "average", capital: 180_000, monthly: 1000, time, received: { months: 52, date: "2031-04" }, contributed: 44_000, deadline_monthly: null, ...overrides };
}

function source(overrides: Partial<StrategyHeadline> = {}, entry: Partial<Omit<PathHeadlineSource, "headline">> = {}): PathHeadlineSource {
  return { headline: headline(overrides), gap: null, required_note: null, ...entry };
}

describe("Valor e Tempo do caminho: as frases", () => {
  it("renda: o valor é o capital pela previsão; o tempo principal é o do recebido, e a previsão vem com o nome, menor", () => {
    const told = story(source(), sampleIncomeObjective(), money);
    expect(told.lead).toBe("Para Renda mensal (média), por este caminho:");
    expect(told.value).toEqual({ label: "Capital para a meta", figure: "R$ 180.000,00", notes: ["à vista, pela previsão dos ativos"] });
    expect(told.time).toEqual({
      label: "Chega pelo recebido",
      figure: "4 anos e 4 meses",
      // O total até lá é da previsão (44 meses): ao lado do recebido (52 meses), enganaria.
      notes: ["pelo recebido em abr/2031 · previsão dos ativos em ago/2030", "aportando R$ 1.000,00 por mês"],
    });
    expect(told.deadline).toBeNull();
    expect(told.same).toBeNull();
  });

  it("os nomes são os da faixa de Estratégias: a mesma coisa tem o mesmo nome nas duas telas", () => {
    for (const objective of [sampleIncomeObjective(), sampleObjective(), sampleObjective({ kind: "class_value", asset_class: "br_reits" })]) {
      const basis = objective.kind === "monthly_income" ? "average" : "value";
      const told = story(source({ basis }), objective, money);
      expect(told.value.label).toBe(valueLabel(objective));
      expect(told.time.label).toBe(timeLabel(objective));
      expect(told.time.notes[0]).toBe(timeDetail(headline({ basis }), objective));
    }
  });

  it("renda sem o recebido no horizonte: nunca diz que chegou; a previsão continua com o nome", () => {
    const told = story(source({ received: null }), sampleIncomeObjective(), money);
    expect(told.time.figure).toBe("não chega");
    expect(told.time.notes[0]).toBe("o recebido não chega no horizonte · previsão dos ativos em ago/2030");
    expect(JSON.stringify(told)).not.toMatch(/atingi|já chegou|conquist/i);
  });

  it("renda com a previsão já cobrindo a meta: nada a mais pela previsão, e o tempo segue sendo o do recebido", () => {
    const told = story(source({ capital: 0, time: null, contributed: null }), sampleIncomeObjective(), money);
    // O mesmo texto da faixa de Estratégias (revisão do designer, P1).
    expect(told.value).toEqual({ label: "Capital para a meta", figure: "Nenhum capital a mais", notes: ["a previsão dos ativos de hoje já cobre a meta"] });
    expect(told.time.figure).toBe("4 anos e 4 meses");
    expect(told.time.notes[0]).toBe("pelo recebido em abr/2031");
  });

  it("com prazo, o aporte por mês até ele vem embaixo, menor; sem prazo, nada", () => {
    const objective = sampleIncomeObjective({ target_date: "2028-12" });
    expect(story(source({ deadline_monthly: 1500 }), objective, money).deadline).toBe("Aporte por mês até dez/2028: R$ 1.500,00");
    expect(story(source({ deadline_monthly: 0 }), objective, money).deadline).toBe("Aporte por mês até dez/2028: sem aporte novo");
    // Sem valor, o motivo da nota do servidor (o mesmo texto do quadro).
    const reason = story(source({ deadline_monthly: null }, { required_note: { already_enough: false, reason: "out_of_reach" } }), objective, money);
    expect(reason.deadline).toBe("Aporte por mês até dez/2028: sem conta: passaria de um quatrilhão de reais por mês");
    // Sem prazo guardado no objetivo, a linha não aparece.
    expect(story(source({ deadline_monthly: 1500 }), sampleIncomeObjective(), money).deadline).toBeNull();
    // Sem a conta do prazo no servidor, também não.
    expect(story(source(), objective, money).deadline).toBeNull();
  });

  it("patrimônio: a duração e a data da previsão com a faixa, o total até lá, e a linha diz por que é igual em todo caminho", () => {
    const told = story(source({ basis: "value", received: null }), sampleObjective(), money);
    expect(told.value).toEqual({ label: "Falta investir", figure: "R$ 180.000,00", notes: ["à vista, em reais de hoje"] });
    expect(told.time).toEqual({
      label: "Chega aportando o de hoje",
      figure: "3 anos e 8 meses",
      notes: ["ago/2030 · faixa mar/2030 a fev/2031", "aportando R$ 1.000,00 por mês (R$ 44.000,00 até lá)"],
    });
    expect(told.same).toBe(SAME_IN_EVERY_PATH);
  });

  it("a faixa sem as pontas (o servidor manda null) não escreve null", () => {
    const open = { months: 44, date: "2030-08", from: null, to: null };
    const told = story(source({ basis: "value", received: null, time: { today: open, nominal: open } }), sampleObjective(), money);
    expect(told.time.notes[0]).toBe("ago/2030");
    const far = { months: 44, date: "2030-08", from: "2030-03", to: null };
    const farTold = story(source({ basis: "value", received: null, time: { today: far, nominal: far } }), sampleObjective(), money);
    expect(farTold.time.notes[0]).toBe("ago/2030 · faixa a partir de mar/2030; o pessimista não chega em 100 anos");
    expect([...told.time.notes, ...farTold.time.notes].join(" ")).not.toMatch(/null|undefined/);
  });

  it("tempo null: não chega no horizonte, sem total até lá", () => {
    const told = story(source({ basis: "value", received: null, time: null, contributed: null }), sampleObjective(), money);
    expect(told.time).toEqual({ label: "Chega aportando o de hoje", figure: "não chega", notes: ["não chega no horizonte", "aportando R$ 1.000,00 por mês"] });
  });

  it("sem capital, o motivo vem da entrada; o prazo não repete o motivo", () => {
    const objective = sampleObjective({ kind: "class_value", asset_class: "br_reits", target_date: "2029-12" });
    expect(story(source({ basis: "value" }), objective, money).same).toBeNull();
    const gap = { code: "not_this_objective" as const };
    const closed = story(
      source({ basis: "value", capital: null, time: null, contributed: null }, { gap, required_note: { already_enough: false, reason: "no_yield" } }),
      objective,
      money,
    );
    expect(closed.value).toEqual({ label: "Capital até FIIs chegar à meta", figure: "Sem conta", notes: [gapText(gap)] });
    expect(closed.deadline).toBeNull();
    // Sem motivo na entrada (o servidor não mandou), a frase da faixa de Estratégias.
    expect(story(source({ basis: "value", capital: null }), objective, money).value.notes).toEqual(["sem conta para este caminho"]);
    // Renda: a classe que não paga provento diz por quê.
    const excluded = story(source({ capital: null }, { gap: { code: "class_excluded" } }), sampleIncomeObjective(), money);
    expect(excluded.value.notes).toEqual(["a classe não paga proventos"]);
  });

  it("sem conta, o Tempo diz só \"Sem conta\": nem data, nem \"não chega\" com outro motivo (revisão do designer, I13)", () => {
    // O servidor manda o recebido e a previsão mesmo no caminho fora da conta: a tela não os mostra.
    const excluded = story(source({ capital: null }, { gap: { code: "class_excluded" } }), sampleIncomeObjective(), money);
    expect(excluded.value).toEqual({ label: "Capital para a meta", figure: "Sem conta", notes: ["a classe não paga proventos"] });
    expect(excluded.time).toEqual({ label: "Chega pelo recebido", figure: "Sem conta", notes: [] });
    const nothing = story(source({ basis: "value", capital: null, received: null }), sampleObjective(), money);
    expect(nothing.time).toEqual({ label: "Chega aportando o de hoje", figure: "Sem conta", notes: [] });
  });

  it("olho fechado mascara todo R$", () => {
    const told = story(source({ deadline_monthly: 1500, basis: "value", received: null }), sampleObjective({ target_date: "2028-12" }), createMoney(true));
    const text = JSON.stringify(told);
    expect(text).not.toMatch(/R\$\s\d/);
    expect(text).toContain(MASK_BRL);
  });

  it("acha o destaque do caminho do seletor entre as entradas de Estratégias, com o motivo e a nota dela; sem o campo, nenhum", () => {
    const fiis = headline({ capital: 90_000 });
    const note = { already_enough: false, reason: null };
    const entries = [
      { params: { kind: "balanced" as const }, headline: null, gap: null, required_note: null },
      { params: { kind: "directed" as const, classes: [{ asset_class: "br_reits" as const, share: 100 }] }, headline: fiis, gap: null, required_note: note },
    ];
    expect(headlineOf(entries, { kind: "directed", classes: [{ asset_class: "br_reits", share: 100 }] })).toEqual({ headline: fiis, gap: null, required_note: note });
    expect(headlineOf(entries, { kind: "balanced" })).toBeNull();
    expect(headlineOf(entries, { kind: "basket", classes: [{ asset_class: "br_stocks", share: 100 }] })).toBeNull();
    expect(headlineOf(undefined, { kind: "balanced" })).toBeNull();
  });
});

describe("Valor e Tempo na tabela dos caminhos (revisão do designer, I4)", () => {
  it("com capital, a célula só tem o número (a base está no cabeçalho); o Tempo, a duração com a data embaixo", () => {
    const cells = plain(pathCells(source(), sampleIncomeObjective(), money));
    expect(cells.value).toEqual({ figure: "R$ 180.000,00", note: null });
    expect(cells.time).toEqual({ figure: "4 anos e 4 meses", note: "pelo recebido em abr/2031 · previsão dos ativos em ago/2030" });
    expect(plain(pathColumnNotes(sampleIncomeObjective(), 600, money))).toEqual({ value: "à vista, pela previsão dos ativos", time: "aportando R$ 600,00 por mês" });
    expect(pathColumnNotes(sampleObjective(), 600, money).value).toBe("à vista, em reais de hoje");
  });

  it("sem conta, o motivo embaixo do Valor e o Tempo sem data; sem capital a mais, o porquê; fora do quadro, diz", () => {
    const excluded = pathCells(source({ capital: null }, { gap: { code: "class_excluded" } }), sampleIncomeObjective(), money);
    expect(excluded).toEqual({ value: { figure: "Sem conta", note: "a classe não paga proventos" }, time: { figure: "Sem conta", note: null } });
    const covered = pathCells(source({ capital: 0 }), sampleIncomeObjective(), money);
    expect(covered.value).toEqual({ figure: "Nenhum capital a mais", note: "a previsão dos ativos de hoje já cobre a meta" });
    expect(pathCells(null, sampleIncomeObjective(), money)).toEqual({
      value: { figure: "Sem conta", note: "fora do quadro de Estratégias" },
      time: { figure: "Sem conta", note: null },
    });
  });

  it("patrimônio: Valor e Tempo iguais em todo caminho viram uma frase só; na renda, os caminhos diferem e não há frase", () => {
    const value = buildStrategies(exampleModel({ kind: "net_worth", income_mode: null, target: 1_000_000, monthly_contribution: 2400 }), { deadline: null, mix: null, basket: null });
    const line = plain(samePathsPair(value, money) ?? "");
    expect(line).toMatch(/^Valor e Tempo são iguais (em todos os caminhos|nos \d+ caminhos com conta): faltam R\$ [\d.]+,\d{2} e a meta chega em \w{3}\/\d{4}, aportando R\$ 2\.400,00 por mês\.$/);
    const income = buildStrategies(exampleModel(), { deadline: null, mix: null, basket: null });
    expect(samePathsPair(income, money)).toBeNull();
  });

  it("renda que a previsão já cobre: nenhum capital a mais em todo caminho, e o Tempo da frase é o do recebido (revisão do designer, I1)", () => {
    const covered = buildStrategies(reachedModel(), { deadline: null, mix: null, basket: null });
    const line = plain(samePathsPair(covered, money) ?? "");
    expect(line).toMatch(/^Valor e Tempo são iguais (em todos os caminhos|nos \d+ caminhos com conta): nenhum capital a mais e o recebido chega à meta em \w{3}\/\d{4}, aportando R\$ [\d.]+,\d{2} por mês\.$/);
    expect(line).not.toMatch(/faltam|a meta chega/);
  });

  it("renda com o mesmo capital em todo caminho: a frase chama o capital de previsão, e o recebido sem data diz que não chega", () => {
    const income = buildStrategies(exampleModel(), { deadline: null, mix: null, basket: null });
    const same = headline({ capital: 50_000, received: null });
    const board = { ...income, strategies: income.strategies.map((e) => ({ ...e, gap: null, headline: same })) };
    expect(plain(samePathsPair(board, money) ?? "")).toBe(
      "Valor e Tempo são iguais em todos os caminhos: o capital pela previsão é R$ 50.000,00 e o recebido não chega no horizonte, aportando R$ 1.000,00 por mês.",
    );
    const value = { ...board, kind: "net_worth" as const, strategies: board.strategies.map((e) => ({ ...e, headline: { ...same, basis: "value" as const, time: null } })) };
    expect(plain(samePathsPair(value, money) ?? "")).toBe(
      "Valor e Tempo são iguais em todos os caminhos: faltam R$ 50.000,00 e a meta não chega no horizonte, aportando R$ 1.000,00 por mês.",
    );
  });
});

describe("Valor e Tempo do caminho: a linha", () => {
  it("não mostra nada enquanto o destaque não vem, nem sem objetivo", () => {
    const { container, rerender } = render(<PathHeadline objective={sampleIncomeObjective()} />);
    expect(container).toBeEmptyDOMElement();
    rerender(<PathHeadline headline={null} objective={sampleIncomeObjective()} />);
    expect(container).toBeEmptyDOMElement();
    rerender(<PathHeadline headline={source()} objective={null} />);
    expect(container).toBeEmptyDOMElement();
  });

  it("com o destaque, os dois números lado a lado com rótulo, o detalhe embaixo e a região viva", () => {
    render(<PathHeadline headline={source({ deadline_monthly: 1500 })} objective={sampleIncomeObjective({ target_date: "2028-12" })} />);
    const lead = screen.getByText("Para Renda mensal (média), por este caminho:");
    expect(lead.parentElement).toHaveAttribute("aria-live", "polite");
    const terms = screen.getAllByRole("term").map((t) => t.textContent);
    expect(terms).toEqual(["Capital para a meta", "Chega pelo recebido"]);
    const values = screen.getAllByRole("definition").map((d) => plain(d.textContent));
    expect(values).toContain("R$ 180.000,00");
    expect(values).toContain("4 anos e 4 meses");
    expect(values).toContain("pelo recebido em abr/2031 · previsão dos ativos em ago/2030");
    expect(plain(screen.getByText(/^Aporte por mês até dez\/2028/).textContent)).toBe("Aporte por mês até dez/2028: R$ 1.500,00");
  });
});
