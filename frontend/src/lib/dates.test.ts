import { describe, expect, it } from "vitest";
import { isoDay, isoMonthLabel, MONTH_ABBR, MONTH_NAMES, MONTH_SHORT, monthLabel, spansYears } from "./dates";

describe("datas e meses em pt-BR", () => {
  it("dia do servidor como texto, sem fuso", () => {
    expect(isoDay("2026-11-05")).toBe("05/11");
    expect(isoDay("2026-11-05", true)).toBe("05/11/2026");
    expect(isoDay("x")).toBe("x");
  });

  it("o ano entra quando a série passa de um ano", () => {
    expect(spansYears("2025-12-31", "2026-01-02")).toBe(true);
    expect(spansYears("2026-01-01", "2026-11-25")).toBe(false);
    expect(spansYears(undefined, "2026-11-25")).toBe(false);
  });

  it("mês curto, com e sem o dia", () => {
    expect(monthLabel(3, 2025)).toBe("mar/2025");
    expect(monthLabel(13, 2025)).toBe("13/2025");
    expect(isoMonthLabel("2026-11")).toBe("nov/2026");
    expect(isoMonthLabel("2026-11-25")).toBe("nov/2026");
    expect(isoMonthLabel("2026-13")).toBe("2026-13");
    expect(isoMonthLabel("x")).toBe("x");
  });

  it("as três listas têm os doze meses", () => {
    expect([MONTH_SHORT.length, MONTH_ABBR.length, MONTH_NAMES.length]).toEqual([12, 12, 12]);
    expect(MONTH_NAMES[2]).toBe("março");
  });
});
