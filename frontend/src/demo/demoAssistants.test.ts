import { describe, expect, it } from "vitest";
import { demoChanges } from "./demoAssistants";

/*
 * A semente das mudanças da demonstração (mcp2 § 5.1; cenários 44 e 45):
 * todos os estados nas duas praças, só com papéis fictícios do universo falso.
 */

const changes = demoChanges((hours) => new Date(Date.parse("2026-12-10T14:32:00-03:00") - hours * 3600 * 1000).toISOString());

describe("a semente das mudanças da demonstração", () => {
  it("tem cada estado ao menos uma vez, na B3 e nos EUA", () => {
    expect(changes.some((c) => c.undone === null && c.can_undo)).toBe(true);
    expect(changes.some((c) => c.undone?.origin === "app")).toBe(true);
    expect(changes.some((c) => c.undone?.origin === "mcp")).toBe(true);
    for (const reason of ["has_records", "limit", "changed_later"] as const) {
      expect(changes.some((c) => c.blocked === reason)).toBe(true);
    }
    expect(new Set(changes.map((c) => c.market))).toEqual(new Set(["b3", "us"]));
    expect(new Set(changes.map((c) => c.action))).toEqual(new Set(["follow", "unfollow", "add_asset", "set_ceiling"]));
    expect(new Set(changes.map((c) => c.id)).size).toBe(changes.length);
  });

  it("usa só os papéis fictícios combinados, nenhum de verdade", () => {
    const allowed = new Set(["FORT3", "FAKE11", "XREIT", "HOLD4", "BETA3", "XETF", "NOVA3", "TIJO11", "DELT3"]);
    for (const change of changes) expect(allowed.has(change.symbol ?? "")).toBe(true);
    expect(changes.map((c) => c.symbol)).not.toContain("ABTC11");
    expect(changes).toHaveLength(11);
  });
});
