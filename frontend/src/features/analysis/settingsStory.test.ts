import { describe, expect, it } from "vitest";
import { countChanges } from "./settingsStory";

describe("countChanges", () => {
  it("sem mudança, zero", () => {
    expect(countChanges({})).toBe(0);
  });

  it("uma regra conta uma vez, mesmo com ligar e limite juntos; as referências contam cada uma", () => {
    expect(countChanges({ rules: { min_abroad: { enabled: false, threshold: 5 }, max_volatility: { threshold: 17.5 } } })).toBe(2);
    expect(countChanges({ bazin_yield: 7, brick_premium: 3, paper_premium: 2 })).toBe(3);
    expect(countChanges({ rules: { min_abroad: { enabled: false } }, bazin_yield: 7 })).toBe(2);
  });
});
