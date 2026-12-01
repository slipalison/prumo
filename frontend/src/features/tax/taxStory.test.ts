import { describe, expect, it } from "vitest";
import type { Darf, DarfCode, TaxMonths } from "../../api/taxTypes";
import { createMoney, MASK_BRL } from "../../lib/money";
import { emptyMonth, sampleMonths } from "../../test/taxHandlers";
import { darfAnswer, darfAnswerText, declarationTitle, declarationYear, detailsSubtitle, exemptionTitle, listJoin, openDarfs, skippedTitle, type OpenDarf } from "./taxStory";

const shown = createMoney(false);
const hidden = createMoney(true);

const open = (year: number, month: number, amount: number, due: string, overdue: boolean, code: DarfCode = "6015"): OpenDarf => ({
  year,
  month,
  code,
  amount,
  due,
  overdue,
});

/** Um ano só com os DARF dados, pagos ou não. */
function yearWith(year: number, today: string, darfs: { month: number; darf: Partial<Darf> }[]): TaxMonths {
  const data = sampleMonths(year);
  data.today = today;
  data.months = Array.from({ length: 12 }, (_, index) => emptyMonth(year, index + 1));
  for (const { month, darf } of darfs) Object.assign(data.months[month - 1]?.darfs[0] ?? {}, darf);
  return data;
}

describe("os DARF em aberto", () => {
  it("junta os anos, separa em atraso de a pagar pelo hoje do servidor e ordena pelo vencimento", () => {
    const list = openDarfs([
      yearWith(2026, "2026-11-25", [
        { month: 9, darf: { payable: true, amount: 750, due_date: "2026-10-30" } },
        { month: 10, darf: { payable: true, amount: 120, due_date: "2026-11-25" } },
        { month: 4, darf: { payable: true, amount: 16, due_date: "2026-05-29", paid: { amount: 16, paid_at: "x", same_amount: true } } },
        { month: 3, darf: { payable: false, amount: 6, due_date: "2026-04-30" } },
      ]),
      yearWith(2025, "2026-11-25", [{ month: 12, darf: { payable: true, amount: 300, due_date: "2026-01-30" } }]),
    ]);
    expect(list.map((d) => [d.year, d.month, d.overdue])).toEqual([
      [2025, 12, true],
      [2026, 9, true],
      // Vence hoje: ainda é a pagar.
      [2026, 10, false],
    ]);
  });
});

describe("a resposta do topo de Impostos", () => {
  it("em atraso vence tudo: soma, os meses e os a pagar no fim", () => {
    const answer = darfAnswer(
      [open(2025, 6, 300, "2025-07-31", true), open(2026, 5, 448.8, "2026-06-30", true), open(2026, 9, 750, "2026-10-30", true), open(2026, 11, 120, "2026-12-31", false)],
      shown,
    );
    expect(answer.status).toBe("bad");
    expect(answer.months).toEqual([
      { year: 2025, month: 6 },
      { year: 2026, month: 5 },
      { year: 2026, month: 9 },
    ]);
    expect(darfAnswerText(answer)).toMatch(
      /^Em atraso: 3 DARFs somam R\$\s1\.498,80: junho de 2025, maio de 2026 e setembro de 2026\. Mais 1 a pagar até 31\/12\/2026\.$/,
    );
  });

  it("um DARF só, e o 6015 e o 4600 do mesmo mês como um mês só", () => {
    expect(darfAnswerText(darfAnswer([open(2026, 5, 448.8, "2026-06-30", true)], shown))).toMatch(
      /^Em atraso: 1 DARF de R\$\s448,80: maio de 2026\.$/,
    );
    const both = darfAnswer([open(2026, 9, 100, "2026-10-30", true), open(2026, 9, 750, "2026-10-30", true, "4600")], shown);
    expect(both.months).toEqual([{ year: 2026, month: 9 }]);
    expect(darfAnswerText(both)).toMatch(/^Em atraso: 2 DARFs somam R\$\s850,00: setembro de 2026\.$/);
  });

  it("com mais de três meses, cita só o mais antigo; mais de um a pagar diz o primeiro vencimento", () => {
    const overdue = [1, 2, 3, 4].map((month) => open(2026, month, 50, `2026-0${month + 1}-28`, true));
    const upcoming = [open(2026, 10, 10, "2026-11-30", false), open(2026, 10, 20, "2026-11-30", false, "4600")];
    const answer = darfAnswer([...overdue, ...upcoming], shown);
    expect(answer.months).toEqual([{ year: 2026, month: 1 }]);
    expect(darfAnswerText(answer)).toMatch(
      /^Em atraso: 4 DARFs somam R\$\s200,00; o mais antigo é de janeiro de 2026\. Mais 2 a pagar; o primeiro vence em 30\/11\/2026\.$/,
    );
  });

  it("sem atraso, os a pagar com o vencimento", () => {
    expect(darfAnswerText(darfAnswer([open(2026, 11, 120, "2026-12-31", false)], shown))).toMatch(
      /^A pagar: 1 DARF de R\$\s120,00 até 31\/12\/2026: novembro de 2026\.$/,
    );
    const two = darfAnswer([open(2026, 10, 10, "2026-11-30", false), open(2026, 11, 20, "2026-12-31", false)], shown);
    expect(two.status).toBe("attention");
    expect(darfAnswerText(two)).toMatch(/^A pagar: 2 DARFs somam R\$\s30,00; o primeiro vence em 30\/11\/2026: outubro de 2026 e novembro de 2026\.$/);
  });

  it("sem nada em aberto, diz que está em dia", () => {
    const answer = darfAnswer([], shown);
    expect(answer.status).toBe("ok");
    expect(darfAnswerText(answer)).toBe("Em dia: Nenhum DARF em aberto.");
  });

  it("com o olho fechado a soma vira máscara; contagem, meses e datas ficam", () => {
    const text = darfAnswerText(darfAnswer([open(2026, 5, 448.8, "2026-06-30", true), open(2026, 11, 1, "2026-12-31", false)], hidden));
    expect(text).toBe(`Em atraso: 1 DARF de ${MASK_BRL}: maio de 2026. Mais 1 a pagar até 31/12/2026.`);
  });

  it("junta a lista em português", () => {
    expect(listJoin([])).toBe("");
    expect(listJoin(["a"])).toBe("a");
    expect(listJoin(["a", "b", "c"])).toBe("a, b e c");
  });
});

describe("o título do isentômetro", () => {
  const now = { year: 2026, month: 11, past: false };
  const before = { year: 2025, month: 12, past: true };
  const limit = 20000;

  it("no mês de hoje: quanto ainda cabe, quanto passou ou que chegou ao limite", () => {
    expect(exemptionTitle({ sales: 12000, limit, remaining: 8000, exempt: true }, now, shown)).toMatch(
      /^Ainda cabem R\$\s8\.000,00 em vendas de ações isentas em novembro$/,
    );
    expect(exemptionTitle({ sales: 25000, limit, remaining: 0, exempt: false }, now, shown)).toMatch(
      /^As vendas de ações de novembro passaram R\$\s5\.000,00 do limite de isenção$/,
    );
    expect(exemptionTitle({ sales: 20000, limit, remaining: 0, exempt: true }, now, shown)).toBe(
      "As vendas de ações de novembro chegaram ao limite de isenção",
    );
  });

  it("num mês que passou, no passado, com o ano", () => {
    expect(exemptionTitle({ sales: 0, limit, remaining: limit, exempt: true }, before, shown)).toBe("Nenhuma venda de ações em dezembro de 2025");
    expect(exemptionTitle({ sales: 15000, limit, remaining: 5000, exempt: true }, before, shown)).toMatch(
      /^As vendas de ações de dezembro de 2025 ficaram R\$\s5\.000,00 abaixo do limite de isenção$/,
    );
    expect(exemptionTitle({ sales: 30000, limit, remaining: 0, exempt: false }, before, shown)).toMatch(
      /^As vendas de ações de dezembro de 2025 passaram R\$\s10\.000,00 do limite de isenção$/,
    );
  });

  it("com o olho fechado, o R$ do título vira máscara", () => {
    expect(exemptionTitle({ sales: 12000, limit, remaining: 8000, exempt: true }, now, hidden)).toBe(
      `Ainda cabem ${MASK_BRL} em vendas de ações isentas em novembro`,
    );
  });
});

describe("declarationTitle", () => {
  it("conta o que há para preencher em cada ficha", () => {
    expect(declarationTitle({ year: 2025, assets: 7, incomes: 4, months: 3 })).toBe(
      "Declaração de 2025: 7 bens, 4 linhas de rendimento e 3 meses de renda variável",
    );
    expect(declarationTitle({ year: 2025, assets: 1, incomes: 1, months: 1 })).toBe(
      "Declaração de 2025: 1 bem, 1 linha de rendimento e 1 mês de renda variável",
    );
  });

  it("sem as fichas, fica nos bens e rendimentos; sem nada, diz isso", () => {
    expect(declarationTitle({ year: 2026, assets: 2, incomes: 0, months: null })).toBe("Declaração de 2026: 2 bens");
    expect(declarationTitle({ year: 2026, assets: 0, incomes: 0, months: 0 })).toBe(
      "Declaração de 2026: nada da carteira para preencher",
    );
    expect(declarationTitle({ year: 2026, assets: 0, incomes: 2, months: 5 })).toBe(
      "Declaração de 2026: 2 linhas de rendimento e 5 meses de renda variável",
    );
  });
});

describe("declarationYear", () => {
  const at = (iso: string) => new Date(`${iso}T12:00:00`);

  it("de janeiro a maio abre no ano que passou, que é o que se entrega", () => {
    expect(declarationYear([2025, 2026], at("2026-04-15"))).toBe(2025);
    expect(declarationYear([2025, 2026], at("2026-05-31"))).toBe(2025);
  });

  it("de junho em diante abre no ano de hoje, para ir conferindo", () => {
    expect(declarationYear([2025, 2026], at("2026-06-01"))).toBe(2026);
    expect(declarationYear([2025, 2026], at("2026-12-01"))).toBe(2026);
  });

  it("sem regra para o ano que passou, fica no de hoje; sem regra para os dois, no último com regra", () => {
    expect(declarationYear([2026], at("2026-03-10"))).toBe(2026);
    expect(declarationYear([2025, 2026], at("2028-08-01"))).toBe(2026);
    expect(declarationYear([2027], at("2026-08-01"))).toBe(2027);
  });

  it("sem ano com regra, nenhum", () => {
    expect(declarationYear([], at("2026-04-15"))).toBeNull();
  });
});

describe("detailsSubtitle", () => {
  it("conta os meses com movimento e diz o que cada um mostra ao abrir", () => {
    expect(detailsSubtitle(1)).toBe("1 mês com movimento; abra um mês para ver as vendas, a compensação do prejuízo e o IR retido na fonte");
    expect(detailsSubtitle(6)).toMatch(/^6 meses com movimento; abra um mês/);
  });
});

describe("skippedTitle", () => {
  it("diz quantos itens ficaram fora da conta, ou que nada ficou", () => {
    expect(skippedTitle(0)).toBe("Nada do seu livro ficou fora da conta");
    expect(skippedTitle(1)).toBe("1 item ficou fora da conta");
    expect(skippedTitle(3)).toBe("3 itens ficaram fora da conta");
  });
});
