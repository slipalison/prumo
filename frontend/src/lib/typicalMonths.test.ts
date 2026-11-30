import { describe, expect, it } from "vitest";
import { typicalAsset } from "../test/typicalMonthsHandlers";
import { createMoney } from "./money";
import {
  cadenceNote,
  historyPhrase,
  isShort,
  isUsual,
  lengthText,
  monthDetail,
  noteOf,
  paysDividends,
  ratioText,
  typicalLevel,
} from "./typicalMonths";

/** O espaço inseparável que o `Intl` põe depois do "R$". */
const NBSP = String.fromCharCode(160);
const plain = (text: string) => text.split(NBSP).join(" ");

const month = (paid: number, observed: number) => ({ years_paid: paid, years_observed: observed });

describe("isUsual", () => {
  it("costuma pagar quem pagou em pelo menos metade dos anos observados", () => {
    expect(isUsual(month(3, 5))).toBe(true);
    expect(isUsual(month(2, 5))).toBe(false);
    expect(isUsual(month(1, 2))).toBe(true);
    expect(isUsual(month(1, 3))).toBe(false);
    expect(isUsual(month(1, 1))).toBe(true);
  });

  it("quem nunca pagou não costuma, mesmo sem anos observados", () => {
    expect(isUsual(month(0, 5))).toBe(false);
    expect(isUsual(month(0, 0))).toBe(false);
  });
});

describe("typicalLevel", () => {
  it("vai de 0 (nunca) a 5 (todos os anos observados)", () => {
    expect([0, 1, 2, 3, 4, 5].map((paid) => typicalLevel(month(paid, 5)))).toEqual([0, 1, 2, 3, 4, 5]);
  });

  it("proporção: 1 de 2 anos é o meio da escala; o único ano é o topo", () => {
    expect(typicalLevel(month(1, 2))).toBe(3);
    expect(typicalLevel(month(1, 1))).toBe(5);
    expect(typicalLevel(month(0, 0))).toBe(0);
  });
});

describe("ratioText e historyPhrase", () => {
  it("diz 4/5, e traço quando nunca pagou", () => {
    expect(ratioText(month(4, 5))).toBe("4/5");
    expect(ratioText(month(0, 5))).toBe("–");
  });

  it("é rótulo de histórico, nunca promessa", () => {
    expect(historyPhrase(month(4, 5))).toBe("pagou em 4 dos últimos 5 anos");
    expect(historyPhrase(month(0, 5))).toBe("não pagou em nenhum dos últimos 5 anos");
    expect(historyPhrase(month(2, 3))).toBe("pagou em 2 dos 3 anos de histórico");
    expect(historyPhrase(month(0, 2))).toBe("não pagou em nenhum dos 2 anos de histórico");
    expect(historyPhrase(month(1, 1))).toBe("pagou no único ano de histórico");
    expect(historyPhrase(month(0, 1))).toBe("não pagou no único ano de histórico");
    expect(historyPhrase(month(0, 0))).toBe("sem histórico nesse mês");
  });
});

describe("lengthText e isShort", () => {
  it("diz quanto o histórico tem", () => {
    expect(lengthText(60)).toBe("5 anos");
    expect(lengthText(32)).toBe("2 anos e 8 meses");
    expect(lengthText(8)).toBe("8 meses");
    expect(lengthText(1)).toBe("1 mês");
    expect(lengthText(13)).toBe("1 ano e 1 mês");
    expect(lengthText(12)).toBe("1 ano");
  });

  it("curto é menos de 60 meses fechados", () => {
    expect(isShort({ history_months: 59 })).toBe(true);
    expect(isShort({ history_months: 60 })).toBe(false);
    expect(isShort({ history_months: null })).toBe(false);
  });
});

describe("cadenceNote", () => {
  it("só diz algo quando o ritmo mudou", () => {
    expect(cadenceNote({ recent_months: 2, earlier_months: 12, changed: true })).toBe("Pagava em 12 meses por ano; nos últimos 12 meses, em 2.");
    expect(cadenceNote({ recent_months: 12, earlier_months: 1, changed: true })).toBe("Pagava em 1 mês por ano; nos últimos 12 meses, em 12.");
    expect(cadenceNote({ recent_months: 12, earlier_months: 12, changed: false })).toBeNull();
    expect(cadenceNote(null)).toBeNull();
  });
});

describe("noteOf", () => {
  it("histórico curto e mudança de ritmo viram notas; o ativo comum não tem nenhuma", () => {
    expect(noteOf(typicalAsset("FICT11", "monthly"))).toEqual([]);
    expect(noteOf(typicalAsset("NOVA3", "young"))).toEqual(["o histórico tem 2 anos e 8 meses: cada mês conta só os anos que existem."]);
    expect(noteOf(typicalAsset("MUDA11", "changed"))).toEqual(["pagava em 12 meses por ano; nos últimos 12 meses, em 2."]);
  });

  it("sem histórico ainda, ou sem pagamento, diz isso", () => {
    expect(noteOf(typicalAsset("XPTO3", "pending"))).toEqual(["o histórico ainda não chegou; o Prumo o busca em segundo plano."]);
    expect(noteOf(typicalAsset("SEMPAG3", "no_payments"))).toEqual(["não pagou provento nos últimos 5 anos, pela fonte."]);
    expect(noteOf({ status: "unsupported", history_months: null, cadence: null })).toEqual([]);
  });
});

describe("monthDetail", () => {
  const asset = typicalAsset("FICT11", "monthly");
  const january = asset.months[0];

  it("junta o histórico, o valor típico por cota, a data com e o ritmo de agora", () => {
    expect(january).toBeDefined();
    if (!january) return;
    expect(plain(monthDetail(january, createMoney(false)))).toBe(
      "janeiro: pagou em 5 dos últimos 5 anos; valor típico de R$ 0,51 por cota, bruto; data com por volta do dia 25; pagou nos últimos 12 meses",
    );
  });

  it("com o olho fechado, o valor sai mascarado e o resto fica", () => {
    if (!january) return;
    const text = monthDetail(january, createMoney(true));
    expect(text).toContain("valor típico de R$ •••• por cota");
    expect(text).not.toMatch(/R\$\s*\d/);
    expect(text).toContain("pagou em 5 dos últimos 5 anos");
  });

  it("mês sem pagamento não inventa valor nem data", () => {
    const semi = typicalAsset("SEMI3", "half_yearly").months[0];
    if (!semi) return;
    expect(monthDetail(semi, createMoney(false))).toBe("janeiro: não pagou em nenhum dos últimos 5 anos");
  });
});

describe("paysDividends", () => {
  it("ações e FIIs, no Brasil e fora, pagam; cripto e renda fixa, só se forem da B3", () => {
    expect(paysDividends({ symbol: "A", assetClass: "br_stocks" })).toBe(true);
    expect(paysDividends({ symbol: "A", assetClass: "br_reits" })).toBe(true);
    expect(paysDividends({ symbol: "A", assetClass: "intl_stocks" })).toBe(true);
    expect(paysDividends({ symbol: "A", assetClass: "us_reits" })).toBe(true);
    expect(paysDividends({ symbol: "A", assetClass: "crypto" })).toBe(false);
    expect(paysDividends({ symbol: "A", assetClass: "fixed_income" })).toBe(false);
    expect(paysDividends({ symbol: "A", assetClass: "crypto", listedOnB3: true })).toBe(true);
  });
});
