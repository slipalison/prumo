import { describe, expect, it } from "vitest";
import { incomeNeed, magicNumber, reserve } from "../../lib/calculators";
import { createMoney, MASK_BRL, MASK_QUANTITY } from "../../lib/money";
import { compoundTitle, incomeProgress, incomeTitle, magicFact, magicTitle, reserveTimeline, reserveTitle } from "./calculatorsStory";

const open = createMoney(false);
const closed = createMoney(true);
const plain = (text: string | null) => (text ?? "").replaceAll(" ", " ");

describe("compoundTitle", () => {
  it("com meta, diz o tempo", () => {
    expect(plain(compoundTitle({ target: 1_000_000, months: 87, horizonYears: 20, balance: 0 }, open))).toBe(
      "Neste cenário, o saldo chega a R$ 1.000.000,00 em 7 anos e 3 meses",
    );
  });
  it("com meta que não chega ou que já foi alcançada", () => {
    expect(plain(compoundTitle({ target: 1000, months: null, horizonYears: 20, balance: 0 }, open))).toBe(
      "Neste cenário, o saldo não chega a R$ 1.000,00 em 100 anos",
    );
    expect(plain(compoundTitle({ target: 1000, months: 0, horizonYears: 20, balance: 0 }, open))).toBe(
      "Neste cenário, o que você já tem cobre R$ 1.000,00",
    );
  });
  it("sem meta, diz o saldo no horizonte", () => {
    expect(plain(compoundTitle({ target: 0, months: null, horizonYears: 1, balance: 1200 }, open))).toBe(
      "Neste cenário, em 1 ano o saldo é R$ 1.200,00",
    );
    expect(compoundTitle({ target: 0, months: null, horizonYears: 10, balance: 1200 }, closed)).toBe(
      `Neste cenário, em 10 anos o saldo é ${MASK_BRL}`,
    );
  });
});

describe("reserva", () => {
  const r = reserve({ monthlyExpense: 4000, months: 6, saved: 9000, monthlySaving: 1000 });
  it("diz a meta e o que falta", () => {
    expect(plain(reserveTitle(6, r, open))).toBe("A reserva de 6 meses de gasto é de R$ 24.000,00; faltam R$ 15.000,00");
    expect(reserveTitle(6, r, closed)).toBe(`A reserva de 6 meses de gasto é de ${MASK_BRL}; faltam ${MASK_BRL}`);
    expect(plain(reserveTimeline(r, 1000, open))).toBe("Separando R$ 1.000,00 por mês, completa em 1 ano e 3 meses.");
  });
  it("sem gasto, pede o gasto; com a reserva feita, diz que já tem", () => {
    expect(reserveTitle(6, reserve({ monthlyExpense: 0, months: 6, saved: 0, monthlySaving: 0 }), open)).toBe(
      "Informe o gasto mensal para ver o valor da reserva",
    );
    const done = reserve({ monthlyExpense: 1000, months: 1, saved: 1000, monthlySaving: 0 });
    expect(plain(reserveTitle(1, done, open))).toBe("A reserva de 1 mês de gasto é de R$ 1.000,00, e você já a tem");
    expect(reserveTimeline(done, 0, open)).toBe("Nada a completar.");
    expect(reserveTimeline(reserve({ monthlyExpense: 0, months: 6, saved: 0, monthlySaving: 0 }), 0, open)).toBeNull();
    expect(reserveTimeline(reserve({ monthlyExpense: 1000, months: 1, saved: 0, monthlySaving: 0 }), 0, open)).toBe(
      "Informe quanto separa por mês para ver em quanto tempo completa.",
    );
  });
});

describe("renda com proventos", () => {
  it("diz o patrimônio e o quanto já cobre", () => {
    const need = incomeNeed(5000, 8, 300_000);
    if (!need) throw new Error("a conta devia existir");
    expect(plain(incomeTitle(5000, 8, need, open))).toBe("Para R$ 5.000,00 por mês a 8,0% ao ano, o patrimônio é de R$ 750.000,00");
    expect(plain(incomeProgress(need, open))).toBe(
      "O patrimônio de hoje pagaria R$ 2.000,00 por mês (40% da renda); faltam R$ 450.000,00.",
    );
    expect(incomeTitle(5000, 8, need, closed)).toBe(`Para ${MASK_BRL} por mês a 8,0% ao ano, o patrimônio é de ${MASK_BRL}`);
    const done = incomeNeed(1000, 10, 500_000);
    if (!done) throw new Error("a conta devia existir");
    expect(plain(incomeProgress(done, open))).toBe("O patrimônio de hoje já paga isso: R$ 4.166,67 por mês.");
  });
  it("sem rendimento, pede o rendimento", () => {
    expect(incomeTitle(5000, 0, null, open)).toBe("Informe um rendimento maior que zero para ver o patrimônio");
  });
});

describe("número mágico", () => {
  const m = magicNumber(142, 0.95, 10);
  if (!m) throw new Error("a conta devia existir");

  it("o título é a conta e a frase é um fato", () => {
    expect(magicTitle("KNRI11", m)).toBe("O número mágico de KNRI11 é de 150 cotas");
    expect(plain(magicFact(m, open))).toBe(
      "Com 150 cotas, o rendimento de um mês compra uma cota nova. Você tem 10 cotas; faltam 140 cotas para o rendimento do mês comprar uma cota, que ao preço informado custariam R$ 19.880,00.",
    );
  });
  it("com o olho fechado, mascara o que é da pessoa e deixa a conta", () => {
    const text = magicFact(m, closed);
    expect(text).toContain("Com 150 cotas");
    expect(text).toContain(`Você tem ${MASK_QUANTITY} cotas; faltam ${MASK_QUANTITY} cotas`);
    expect(text).toContain(MASK_BRL);
    expect(text).not.toMatch(/R\$\s*\d/);
  });
  it("concorda o singular e o que já passou do número", () => {
    expect(magicFact(magicNumber(100, 1, 99) ?? m, open)).toContain("falta 1 cota ");
    expect(magicFact(magicNumber(100, 1, 100) ?? m, open)).toContain("Você tem 100 cotas: já passa desse número.");
    expect(magicFact(magicNumber(100, 1, null) ?? m, open)).toBe("Com 100 cotas, o rendimento de um mês compra uma cota nova.");
    expect(magicTitle(null, magicNumber(1, 1, null))).toBe("O número mágico é de 1 cota");
    expect(magicTitle(null, null)).toBe("Informe o preço e o último rendimento por cota para ver o número mágico");
  });
  it("nunca recomenda", () => {
    const text = magicFact(m, open) + magicTitle("KNRI11", m);
    expect(text).not.toMatch(/compre|vale a pena|recomend|barato|caro/i);
  });
});
