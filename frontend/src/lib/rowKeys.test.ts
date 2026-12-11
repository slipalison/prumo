import { renderHook } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { keyBySource, useOpaqueKeys } from "./rowKeys";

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

describe("useOpaqueKeys", () => {
  const signature = (s: Sale) => `${s.symbol}|${s.date}|${s.proceeds}`;

  it("a chave não diz nada da linha, é única e segue a linha quando o servidor manda outra ordem", () => {
    const sales: Sale[] = [
      { symbol: "VOOX", date: "2026-08-03", proceeds: 1400 },
      { symbol: "VOOX", date: "2026-08-03", proceeds: 1500 },
      { symbol: "VOOX", date: "2026-08-03", proceeds: 1500 },
    ];
    const { result, rerender } = renderHook(({ rows }) => useOpaqueKeys(rows, signature), { initialProps: { rows: sales } });
    const first = result.current;
    expect(new Set(first).size).toBe(3);
    expect(first.join(" ")).not.toMatch(/VOOX|2026|1400|1500/);
    // Outra ordem, com cópias novas (outro pedido): a de 1400 leva a mesma chave.
    rerender({ rows: [...sales].reverse().map((s) => ({ ...s })) });
    expect(result.current[2]).toBe(first[0]);
    expect(new Set(result.current).size).toBe(3);
  });
});
