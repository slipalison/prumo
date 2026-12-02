import { describe, expect, it } from "vitest";
import type { UsAsset } from "../../api/usFundamentalsTypes";
import { createMoney } from "../../lib/money";
import { isB3Ticker, usAssetSummary } from "./usAssetStory";

const asset = (now: UsAsset["now"]): UsAsset => ({
  symbol: "XMPL",
  name: "Exemplo Corp",
  class: "intl_stocks",
  sic_description: null,
  reason: null,
  asset_id: null,
  now,
  usd_brl: { rate: 5.5, as_of: "2026-12-01T20:00:00Z" },
});

describe("usAssetSummary", () => {
  const money = createMoney(false);

  it("diz o preço em dólar, em reais e a variação", () => {
    const text = usAssetSummary(
      asset({ price: 200, currency: "USD", as_of: "2026-12-01T20:00:00Z", previous_close: 197.6, previous_date: "2026-11-30", day_change: 0.012146 }),
      money,
    );
    expect(text).toMatch(/^XMPL está a US\$\s?200,00 \(R\$\s?1\.100,00\), \+1,21% sobre o fechamento de 30\/11\/2026\.$/);
  });

  it("sem fechamento anterior, só o preço; sem cotação, diz", () => {
    expect(usAssetSummary(asset({ price: 200, currency: "USD", as_of: "x", previous_close: null, previous_date: null, day_change: null }), money)).toMatch(/\.$/);
    expect(usAssetSummary(asset(null), money)).toBe("XMPL: sem cotação agora.");
  });

  it("o olho fechado mascara os dois valores", () => {
    const text = usAssetSummary(
      asset({ price: 200, currency: "USD", as_of: "x", previous_close: null, previous_date: null, day_change: null }),
      createMoney(true),
    );
    expect(text).not.toMatch(/200/);
    expect(text).toMatch(/US\$ ••••/);
  });
});

describe("isB3Ticker", () => {
  it("separa a B3 dos EUA", () => {
    expect(isB3Ticker("PETR4")).toBe(true);
    expect(isB3Ticker("knri11")).toBe(true);
    expect(isB3Ticker("AAPL")).toBe(false);
    expect(isB3Ticker("BRK-B")).toBe(false);
    expect(isB3Ticker("O")).toBe(false);
  });
});
