import { describe, expect, it } from "vitest";
import type { UsFfo, UsFundamentals } from "../../api/usFundamentalsTypes";
import { ffoStory, usSharesNote } from "./usStory";

const known = (value: number) => ({ value, gap: null });

const ffo = (value: number, payout: number | null): UsFfo => ({
  net_income: known(100),
  depreciation: known(250),
  impairment: 30,
  impairment_reported: true,
  gains: 20,
  gains_reported: true,
  value: known(value),
  per_share: known(4),
  dividends_to_ffo: payout === null ? { value: null, gap: "not_reported" } : known(payout),
  affo: { value: null, gap: "not_computable" },
  reported: null,
});

describe("ffoStory", () => {
  it("diz o P/FFO e quanto do FFO virou dividendo", () => {
    expect(ffoStory(ffo(360, 0.75), known(15))).toBe("O REIT vale em bolsa 15,0× o FFO dos 12 meses e pagou em dividendos 75% do FFO.");
  });

  it("diz quando o dividendo passou do FFO", () => {
    expect(ffoStory(ffo(360, 1.2), { value: null, gap: "no_quote" })).toBe("Pagou em dividendos 120% do FFO, mais do que a operação gerou.");
  });

  it("FFO negativo é dito, sem múltiplo", () => {
    expect(ffoStory(ffo(-10, null), known(15))).toMatch(/negativo/);
  });

  it("sem número não diz nada", () => {
    expect(ffoStory({ ...ffo(0, null), value: { value: null, gap: "not_reported" } }, known(15))).toBeUndefined();
    expect(ffoStory(ffo(360, null), { value: null, gap: "no_quote" })).toBeUndefined();
  });
});

describe("usSharesNote", () => {
  const us = (gap: UsFundamentals["shares"]["gap"], other: string[] = []) =>
    ({ shares: { reported: null, reported_on: null, source: null, current: null, other_classes: other, gap } }) as unknown as UsFundamentals;

  it("nomeia o problema de cada contagem", () => {
    expect(usSharesNote(us("share_classes", ["XMPL-A"]))).toMatch(/XMPL-A/);
    expect(usSharesNote(us("foreign_issuer"))).toMatch(/ADR/);
    expect(usSharesNote(us("no_shares"))).toMatch(/contagem/);
    expect(usSharesNote(us(null))).toBeNull();
  });
});
