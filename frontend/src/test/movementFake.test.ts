import { describe, expect, it } from "vitest";
import type { MovementRow, Reading } from "../api/movementTypes";
import { CRASH, daysOf, LAST_SESSION, movementOf, PAPERS } from "./movementFake";
import { CALM } from "./movementHandlers";
import { marketMovements } from "./movementMarket";
import { fakeMovementNews } from "./movementNewsFake";

const UNUSUAL: readonly Reading[] = ["euphoria", "panic", "backed", "few_trades", "fragile"];
const options = { last: LAST_SESSION, owned: [], covered: 0, uncovered: [] };
const calm = marketMovements(CALM.session_state, LAST_SESSION, options);
const crash = marketMovements(CALM.session_state, CRASH, options);

const count = (rows: readonly MovementRow[], ...readings: Reading[]) => rows.filter((row) => readings.includes(row.reading)).length;
const read = (rows: readonly MovementRow[]) => rows.filter((row) => row.change_percent !== null);

describe("o pregão falso", () => {
  it("o calmo tem as contagens da especificação: 45 de 560, e 57 sem leitura", () => {
    expect(read(calm.rows)).toHaveLength(560);
    expect(calm.rows).toHaveLength(617);
    expect(count(calm.rows, ...UNUSUAL)).toBe(45);
    expect(["euphoria", "panic", "backed", "few_trades", "fragile", "with_market"].map((r) => count(calm.rows, r as Reading))).toEqual([4, 3, 23, 6, 9, 0]);
    const stocks = read(calm.rows).filter((row) => row.group === "stocks");
    const side = (sign: number) => stocks.filter((row) => Math.sign(row.change_percent ?? 0) === sign).length;
    expect([side(1), side(-1), side(0)]).toEqual([168, 129, 13]);
  });

  it("o do mercado inteiro tem 325 linhas fora do comum e 196 que foram junto", () => {
    expect(count(crash.rows, ...UNUSUAL)).toBe(325);
    expect(["euphoria", "panic", "backed", "few_trades", "fragile", "with_market", "common"].map((r) => count(crash.rows, r as Reading))).toEqual([12, 76, 152, 40, 45, 196, 32]);
    expect(count(crash.rows, "no_reading", "no_trade")).toBe(73);
    expect(crash.groups.map((g) => g.market_change_percent)).toEqual([-19.92, -5.54]);
  });

  it("nenhum papel que caiu é Euforia, nem um que subiu é Pânico", () => {
    for (const { rows } of [calm, crash]) {
      expect(rows.filter((row) => row.reading === "euphoria" && (row.change_percent ?? 0) <= 0)).toEqual([]);
      expect(rows.filter((row) => row.reading === "panic" && (row.change_percent ?? 0) >= 0)).toEqual([]);
    }
  });

  it("negócios e volume andam juntos: quem costuma negociar milhares de vezes não aparece com meia dúzia", () => {
    for (const { rows } of [calm, crash]) {
      for (const row of rows) {
        const { symbol, trades, normal_trades: normal, volume, normal_volume: usual } = row;
        if (trades === null || normal === null || volume === null || usual === null) continue;
        const [times, money] = [trades / normal, volume / usual];
        // O tamanho médio de um negócio no dia fica perto do de sempre; quem tem dois ou três negócios varia mais.
        if (trades >= 20 && normal >= 100) expect(money / times, symbol).toBeGreaterThan(0.4);
        if (trades >= 20 && normal >= 100) expect(money / times, symbol).toBeLessThan(2.5);
        if (trades < 20) expect(normal, symbol).toBeLessThan(300);
      }
    }
  });

  it("a página do papel mostra o mesmo dia da lista", () => {
    for (const reading of ["euphoria", "panic", "backed", "few_trades", "fragile"] as const) {
      const row = calm.rows.find((candidate) => candidate.reading === reading && candidate.symbol.startsWith("Q"));
      const day = daysOf(row?.symbol ?? "", LAST_SESSION).at(-1);
      expect(day, reading).toMatchObject({ reading, trades: row?.trades, change_percent: row?.change_percent, volume_ratio: row?.volume_ratio });
    }
  });

  it("as notícias vêm da mais perto do dia para a mais longe; nos últimos 30 dias, da mais nova", () => {
    for (const scope of ["asset", "sector"] as const) {
      for (const mode of ["ready", "many"] as const) {
        const near = fakeMovementNews({ symbol: "BETA3", session: LAST_SESSION, scope, window: "near" }, mode);
        for (const items of [near.headlines.items, near.documents.items]) {
          const away = items.map((item) => Math.abs(item.sessions_from));
          expect(away, `${scope} ${mode}`).toEqual([...away].sort((a, b) => a - b));
        }
        const month = fakeMovementNews({ symbol: "BETA3", session: LAST_SESSION, scope, window: "30d" }, mode).headlines.items.map((item) => item.sessions_from);
        expect(month, `${scope} ${mode}`).toEqual([...month].sort((a, b) => b - a));
      }
    }
  });

  it("cada papel com nome é o caso que a especificação pede", () => {
    const last = Object.fromEntries(PAPERS.map((paper) => [paper.symbol, daysOf(paper.symbol, LAST_SESSION).at(-1)?.reading]));
    expect(last).toMatchObject({
      FORT3: "euphoria",
      DELT3: "panic",
      GAMA11: "backed",
      FAKE11: "few_trades",
      BETA3: "fragile",
      CURT3: "fragile",
      ALFA4: "common",
      HOLD4: "common",
      FOFS11: "common",
      NOVA3: "no_reading",
      TIJO11: "no_reading",
      RECU3: "no_reading",
      PAPL11: "no_trade",
    });
    const onCrash = (symbol: string) => daysOf(symbol, LAST_SESSION).find((day) => day.session === CRASH)?.reading;
    expect(onCrash("AERF3")).toBe("with_market");
    expect(onCrash("SOLO3")).toBe("backed");
    expect(daysOf("BETA3", LAST_SESSION).filter((day) => UNUSUAL.includes(day.reading))).toHaveLength(6);
    expect(daysOf("FOFS11", LAST_SESSION).at(-1)?.times_usual).toBeCloseTo(1.96, 2);
  });

  it("ETF e cripto respondem com o motivo, sem dias", () => {
    expect(movementOf("BOVX11", CALM.session_state, null)).toMatchObject({ coverage: "etf", days: [] });
    expect(movementOf("QBTC11", CALM.session_state, null)).toMatchObject({ coverage: "crypto", days: [] });
  });
});
