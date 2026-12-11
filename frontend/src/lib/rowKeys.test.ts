import { describe, expect, it } from "vitest";
import { keyBySource } from "./rowKeys";

type Sale = { symbol: string; date: string; proceeds: number };

describe("keyBySource", () => {
  const sales: Sale[] = [
    { symbol: "VOOX", date: "2026-08-03", proceeds: 1400 },
    { symbol: "VOOX", date: "2026-08-03", proceeds: 1500 },
    { symbol: "LOSS", date: "2026-04-01", proceeds: 4770 },
  ];

  it("duas linhas iguais têm chaves diferentes, e a chave de cada uma não muda quando a lista reordena", () => {
    const key = keyBySource(sales, (s) => `${s.symbol}-${s.date}`);
    const keys = sales.map(key);
    expect(new Set(keys).size).toBe(3);
    const reversed = [...sales].reverse();
    expect(reversed.map(key)).toEqual([...keys].reverse());
  });

  it("a chave leva só o que identifica a linha, nunca o valor", () => {
    const key = keyBySource(sales, (s) => `${s.symbol}-${s.date}`);
    expect(sales.map(key).join(" ")).not.toMatch(/1400|1500|4770/);
  });
});
