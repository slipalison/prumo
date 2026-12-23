import { describe, expect, it } from "vitest";
import { sortRows, type SortSpec } from "../../lib/sort";
import { daysOf, LAST_SESSION } from "../../test/movementFake";
import { CALM } from "../../test/movementHandlers";
import { marketMovements } from "../../test/movementMarket";
import { DAY_SORT, periodSort, SECTOR_SORT, SESSIONS_SORT } from "./movementSort";
import { READINGS } from "./movementText";

const market = marketMovements(CALM.session_state, LAST_SESSION, { last: LAST_SESSION, owned: [], covered: 0, uncovered: [] });

/** Em cada coluna, o maior primeiro, quem não tem número no fim e ninguém se perde. */
function checkEveryField<T>(spec: SortSpec<T>, rows: readonly T[]) {
  for (const field of spec.fields) {
    if (field.kind !== "number") continue;
    const sorted = sortRows(rows, spec, { by: field.key, dir: "desc" });
    expect(sorted, field.key).toHaveLength(rows.length);
    const values = sorted.map((row) => field.value(row) ?? null);
    const known = values.filter((value): value is number => typeof value === "number");
    expect(known.length, field.key).toBeGreaterThan(0);
    expect(known, field.key).toEqual([...known].sort((a, b) => b - a));
    expect(values.slice(0, known.length), field.key).toEqual(known);
  }
}

describe("as ordens dos movimentos", () => {
  it("toda coluna de número ordena, com o que falta no fim", () => {
    checkEveryField(DAY_SORT, market.rows);
    checkEveryField(periodSort("5"), market.rows);
    checkEveryField(periodSort("20"), market.rows);
    checkEveryField(SECTOR_SORT, market.sectors);
    checkEveryField(SESSIONS_SORT, daysOf("BETA3", LAST_SESSION));
  });

  it("a de sempre: o que mais se afastou primeiro, o setor que mais caiu e o pregão mais recente", () => {
    const [first, second] = sortRows(market.rows, DAY_SORT, null);
    expect(first?.times_usual ?? 0).toBeGreaterThanOrEqual(second?.times_usual ?? 0);
    const sectors = sortRows(market.sectors, SECTOR_SORT, null).map((sector) => sector.change_percent).filter((change) => change !== null);
    expect(sectors).toEqual([...sectors].sort((a, b) => a - b));
    expect(sortRows(daysOf("BETA3", LAST_SESSION), SESSIONS_SORT, null)[0]?.session).toBe(LAST_SESSION);
  });

  it("a leitura segue a ordem fixa, de Euforia a Não negociou", () => {
    const readings = sortRows(market.rows, DAY_SORT, { by: "reading", dir: "asc" }).map((row) => READINGS.indexOf(row.reading));
    expect(readings).toEqual([...readings].sort((a, b) => a - b));
  });
});
