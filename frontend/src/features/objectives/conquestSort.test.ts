import { describe, expect, it } from "vitest";
import { sortRows } from "../../lib/sort";
import { sampleBenchmark } from "../../test/benchmarkHandlers";
import { achievedObjective } from "../../test/objectivesHandlers";
import { CONQUEST_SORT, conquestList } from "./conquestSort";

/*
 * A ordem das Conquistas (docs/design.md, "Ordenar tabelas e listas"): as de
 * valor e as de índice numa lista só. Dados FICTÍCIOS.
 */

describe("Conquistas: uma lista só, pela data", () => {
  const older = achievedObjective({ id: "o-old", target: 10_000, achieved_at: "2026-03-01T12:00:00Z" });
  const newer = achievedObjective({ id: "o-new", target: 50_000, achieved_at: "2026-10-15T15:00:00Z" });
  const index = sampleBenchmark({ id: "b-1", status: "achieved", achieved_at: "2026-06-20T12:00:00Z" });
  const keys = (state: Parameters<typeof sortRows>[2]) => sortRows(conquestList([newer, older], [index]), CONQUEST_SORT, state).map((c) => c.key);

  it("por padrão, da mais recente para a mais antiga, com a de índice entre as de valor", () => {
    expect(keys(null)).toEqual(["o-new", "benchmark:b-1", "o-old"]);
    expect(keys({ by: "achieved_at", dir: "asc" })).toEqual(["o-old", "benchmark:b-1", "o-new"]);
  });

  it("pela meta, a conquista de índice (sem meta em número) fica no fim nos dois sentidos", () => {
    expect(keys({ by: "target", dir: "desc" })).toEqual(["o-new", "o-old", "benchmark:b-1"]);
    expect(keys({ by: "target", dir: "asc" })).toEqual(["o-old", "o-new", "benchmark:b-1"]);
  });

  it("pelo objetivo, o nome que o cartão escreve", () => {
    const names = sortRows(conquestList([newer, older], [index]), CONQUEST_SORT, { by: "name", dir: "asc" }).map((c) => c.name);
    expect(names[0]).toMatch(/^Ganhar /);
  });
});
