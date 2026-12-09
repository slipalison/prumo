import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { createMoney, MASK_BRL } from "../../lib/money";
import { sampleIncomeObjective, sampleObjective } from "../../test/objectivesHandlers";
import { headlineOf, headlineStory, SAME_IN_EVERY_PATH, type StrategyHeadline } from "./headline";
import { PathHeadline } from "./PathHeadline";

/*
 * Valor e Tempo do caminho escolhido (decisões do dono, 2026-12-09). FICTÍCIO.
 */

const money = createMoney(false);

/** O real usa espaço que não quebra entre "R$" e o número; aqui, espaço comum para comparar. */
const plain = <T,>(value: T): T => JSON.parse(JSON.stringify(value).replaceAll("\u00a0", " ")) as T;

/** As frases com espaço comum. */
const story = (...args: Parameters<typeof headlineStory>) => plain(headlineStory(...args));

const time = {
  today: { months: 44, date: "2030-08", from: "2030-03", to: "2031-02" },
  nominal: { months: 47, date: "2030-11", from: "2030-05", to: "2031-06" },
};

function headline(overrides: Partial<StrategyHeadline> = {}): StrategyHeadline {
  return { basis: "average", capital: 180_000, monthly: 1000, time, received: { months: 52, date: "2031-04" }, contributed: 44_000, deadline_monthly: null, ...overrides };
}

describe("Valor e Tempo do caminho: as frases", () => {
  it("renda: o valor é quanto falta investir pela previsão; o tempo principal é o do recebido, e a previsão vem com o nome, menor", () => {
    const told = story(headline(), sampleIncomeObjective(), money);
    expect(told.lead).toBe("Para Renda mensal (média), por este caminho:");
    expect(told.value).toEqual({ label: "Falta investir", figure: "R$ 180.000,00", notes: ["à vista, pela previsão dos ativos"] });
    expect(told.time.label).toBe("Chega pelo recebido");
    expect(told.time.figure).toBe("abr/2031");
    expect(told.time.notes).toEqual([
      "daqui a 4 anos e 4 meses, aportando R$ 1.000,00 por mês (R$ 44.000,00 até lá)",
      "previsão pelos ativos: ago/2030 (de mar/2030 a fev/2031)",
    ]);
    expect(told.deadline).toBeNull();
    expect(told.same).toBeNull();
  });

  it("renda sem o recebido no horizonte: nunca diz que chegou; a previsão continua com o nome", () => {
    const told = story(headline({ received: null }), sampleIncomeObjective(), money);
    expect(told.time.figure).toBe("Fora do horizonte");
    expect(told.time.notes.join(" ")).toMatch(/os 12 meses fechados não chegam à meta/);
    expect(told.time.notes.at(-1)).toBe("previsão pelos ativos: ago/2030 (de mar/2030 a fev/2031)");
    expect(JSON.stringify(told)).not.toMatch(/atingi|já chegou|conquist/i);
  });

  it("renda com a previsão já cobrindo a meta: nada a mais pela previsão, e o tempo segue sendo o do recebido", () => {
    const told = story(headline({ capital: 0, time: null }), sampleIncomeObjective(), money);
    expect(told.value).toEqual({ label: "Falta investir", figure: "Nada a mais", notes: ["a previsão dos ativos de hoje já cobre a meta"] });
    expect(told.time.figure).toBe("abr/2031");
    expect(told.time.notes.at(-1)).toBe("a previsão pelos ativos não chega no horizonte da conta");
  });

  it("com prazo, o aporte por mês até ele vem ao lado, menor", () => {
    const objective = sampleIncomeObjective({ target_date: "2028-12" });
    expect(story(headline({ deadline_monthly: 1500 }), objective, money).deadline).toBe("Para chegar no prazo (dez/2028): R$ 1.500,00 por mês.");
    expect(story(headline({ deadline_monthly: 0 }), objective, money).deadline).toBe("Para chegar no prazo (dez/2028): sem aporte novo.");
    // Sem prazo guardado no objetivo, a linha não aparece.
    expect(story(headline({ deadline_monthly: 1500 }), sampleIncomeObjective(), money).deadline).toBeNull();
  });

  it("patrimônio: a data é a de reais de hoje, a da época embaixo, e a linha diz por que é igual em todo caminho", () => {
    const told = story(headline({ basis: "value", received: null }), sampleObjective(), money);
    expect(told.value.notes).toEqual(["à vista, em reais de hoje"]);
    expect(told.time).toEqual({
      label: "Quando chega",
      figure: "ago/2030",
      notes: ["daqui a 3 anos e 8 meses, aportando R$ 1.000,00 por mês (R$ 44.000,00 até lá)", "de mar/2030 a fev/2031 · em reais da época: nov/2030"],
    });
    expect(told.same).toBe(SAME_IN_EVERY_PATH);
  });

  it("valor numa classe: o capital muda por caminho, então sem a frase do igual; caminho que não fecha diz sem conta", () => {
    const objective = sampleObjective({ kind: "class_value", asset_class: "br_reits" });
    expect(story(headline({ basis: "value" }), objective, money).same).toBeNull();
    const closed = story(headline({ basis: "value", capital: null, time: null, contributed: null }), objective, money);
    expect(closed.value.figure).toBe("Sem conta");
    expect(closed.time).toEqual({ label: "Quando chega", figure: "Não chega", notes: ["no horizonte da conta, aportando R$ 1.000,00 por mês"] });
  });

  it("olho fechado mascara todo R$", () => {
    const told = story(headline({ deadline_monthly: 1500 }), sampleIncomeObjective({ target_date: "2028-12" }), createMoney(true));
    const text = JSON.stringify(told);
    expect(text).not.toMatch(/R\$\s\d/);
    expect(text).toContain(MASK_BRL);
  });

  it("acha o destaque do caminho do seletor entre as entradas de Estratégias; sem o campo, nenhum", () => {
    const fiis = headline({ capital: 90_000 });
    const entries = [
      { params: { kind: "balanced" as const } },
      { params: { kind: "directed" as const, classes: [{ asset_class: "br_reits" as const, share: 100 }] }, headline: fiis },
    ];
    expect(headlineOf(entries, { kind: "directed", classes: [{ asset_class: "br_reits", share: 100 }] })).toBe(fiis);
    expect(headlineOf(entries, { kind: "balanced" })).toBeNull();
    expect(headlineOf(entries, { kind: "basket", classes: [{ asset_class: "br_stocks", share: 100 }] })).toBeNull();
    expect(headlineOf(undefined, { kind: "balanced" })).toBeNull();
  });
});

describe("Valor e Tempo do caminho: a linha", () => {
  it("não mostra nada enquanto o destaque não vem, nem sem objetivo", () => {
    const { container, rerender } = render(<PathHeadline objective={sampleIncomeObjective()} />);
    expect(container).toBeEmptyDOMElement();
    rerender(<PathHeadline headline={null} objective={sampleIncomeObjective()} />);
    expect(container).toBeEmptyDOMElement();
    rerender(<PathHeadline headline={headline()} objective={null} />);
    expect(container).toBeEmptyDOMElement();
  });

  it("com o destaque, os dois números lado a lado com rótulo, o detalhe embaixo e a região viva", () => {
    render(<PathHeadline headline={headline({ deadline_monthly: 1500 })} objective={sampleIncomeObjective({ target_date: "2028-12" })} />);
    const lead = screen.getByText("Para Renda mensal (média), por este caminho:");
    expect(lead.parentElement).toHaveAttribute("aria-live", "polite");
    const terms = screen.getAllByRole("term").map((t) => t.textContent);
    expect(terms).toEqual(["Falta investir", "Chega pelo recebido"]);
    const values = screen.getAllByRole("definition").map((d) => plain(d.textContent));
    expect(values).toContain("R$ 180.000,00");
    expect(values).toContain("abr/2031");
    expect(screen.getByText("Para chegar no prazo (dez/2028): R$ 1.500,00 por mês.")).toBeInTheDocument();
  });
});
