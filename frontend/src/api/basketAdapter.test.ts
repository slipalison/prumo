import { describe, expect, it } from "vitest";
import { ASSET_CLASSES } from "./types";
import { assetCriteriaOf as sheetOf, CANDIDATE_SEEDS, candidatesPage, DEFAULT_SETTINGS, studyOf as studyRows } from "../test/basketFake";
import { wireAssetCriteria, wireBasketFromCounts, wireCandidatesPage, wireCriteria, wireStudyOf } from "../test/basketWire";
import { assetCriteriaOf, basketMembersOf, candidatesPageOf, originOf, rowCriteriaOf, scaleOf, studyOf } from "./basketAdapter";

/*
 * A tela lê a forma de `basketAdapter`; o servidor manda a do contrato da
 * H-back. O banco falso faz o caminho inverso (test/basketWire.ts): se a
 * volta não devolve a mesma coisa, a tela dos testes e da demonstração não
 * seria a do servidor.
 */

const settings = [DEFAULT_SETTINGS, { basket_size: 3, min_liquidity: 0, max_per_segment: 1 }];

describe("basketAdapter: a régua do servidor na forma da tela", () => {
  it.each(ASSET_CLASSES.flatMap((c) => settings.flatMap((s) => [true, false].map((income) => [c, s, income] as const))))(
    "%s com %o (renda: %s): a volta devolve a mesma página",
    (assetClass, rule, income) => {
      const page = candidatesPage(assetClass, CANDIDATE_SEEDS[assetClass], rule, "g-1", income);
      expect(candidatesPageOf(wireCandidatesPage(page, income))).toEqual({ ...page, as_of: null });
    },
  );

  it.each(Object.values(CANDIDATE_SEEDS).flat().map((seed) => [seed.symbol, seed] as const))("%s: a folha De onde vem volta igual", (_symbol, seed) => {
    const sheet = sheetOf(seed);
    expect(assetCriteriaOf(wireAssetCriteria(sheet, seed.asset_class))).toEqual(sheet);
  });

  it("os membros de fora em Para estudar voltam iguais", () => {
    const rows = ASSET_CLASSES.flatMap((c) => candidatesPage(c, CANDIDATE_SEEDS[c], DEFAULT_SETTINGS, null, false).rows);
    const study = studyRows(rows);
    expect(study.length).toBeGreaterThan(0);
    expect(study.map((m) => studyOf(wireStudyOf(m)))).toEqual(study);
  });

  it("a régua do Rastreador sai do CriteriaDto; sem questionário, null", () => {
    const [seed] = CANDIDATE_SEEDS.br_reits;
    if (!seed) throw new Error("sem semente de FII");
    const sheet = sheetOf(seed);
    const scale = sheet.scale ?? "real_estate";
    expect(rowCriteriaOf(wireCriteria({ ...sheet, scale }))).toEqual({
      yes: sheet.yes,
      no: sheet.no,
      no_data: sheet.no_data,
      out_of_scale: sheet.out_of_scale,
      adherence_percent: sheet.adherence_percent,
      coverage_percent: sheet.coverage_percent,
      sufficient: sheet.sufficient,
      in_portfolio: sheet.in_portfolio,
      full_score: sheet.full_score,
    });
    expect(rowCriteriaOf(null)).toBeNull();
    expect(rowCriteriaOf(undefined)).toBeNull();
  });

  it("a origem sai do mercado e do tipo; a régua dos EUA, da família", () => {
    expect(originOf("b3", "unit", "br_stocks")).toBe("b3_unit");
    expect(originOf("b3", "etf", "br_stocks")).toBe("b3_etf");
    expect(originOf("us", "stock", "us_reits")).toBe("us_reit");
    expect(originOf("us", "etf", "intl_stocks")).toBe("us_etf");
    expect(originOf("us", "stock", "intl_stocks")).toBe("us_stock");
    // Só na carteira, sem tipo conhecido: a família da classe.
    expect(originOf("b3", null, "br_reits")).toBe("b3_fund");
    expect(originOf("b3", null, "fixed_income")).toBe("b3_stock");
    expect(originOf("us", null, "us_reits")).toBe("us_reit");
    expect(scaleOf("b3", "real_estate")).toBe("real_estate");
    expect(scaleOf("us", "stocks")).toBe("us_stocks");
  });

  it("a régua só para ver volta igual; sem questionário e sem tipo, a régua sai da classe", () => {
    const page = candidatesPage("br_reits", CANDIDATE_SEEDS.br_reits, settings[1] ?? DEFAULT_SETTINGS, null, false);
    const wire = wireCandidatesPage(page, false, true);
    expect(wire.preview).toBe(true);
    expect(candidatesPageOf(wire)).toEqual({ ...page, as_of: null });
    const [first] = wire.rows;
    if (!first) throw new Error("sem linha");
    const [row] = candidatesPageOf({ ...wire, rows: [{ ...first, kind: null, criteria: null }] }).rows;
    expect(row?.origin).toBe("b3_fund");
    expect(row?.scale).toBe("real_estate");
  });

  it("a cesta do caminho vira a contagem por classe", () => {
    const wire = wireBasketFromCounts([
      { asset_class: "br_reits", share: 60, members: 5, outside: 3 },
      { asset_class: "br_stocks", share: 40, members: 0, outside: 0 },
    ]);
    expect(wire.outside).toBe(3);
    expect(basketMembersOf(wire)).toEqual([
      { asset_class: "br_reits", members: 5, outside: 3 },
      { asset_class: "br_stocks", members: 0, outside: 0 },
    ]);
    expect(basketMembersOf(null)).toBeNull();
  });

  it("sem questionário, a folha usa as perguntas manuais e não tem régua", () => {
    const sheet = assetCriteriaOf({
      symbol: "XYZW3",
      market: "b3",
      asset_class: "br_stocks",
      in_portfolio: false,
      asset_id: null,
      needs_study: true,
      criteria: null,
      questions: [],
      manual_questions: 12,
    });
    expect(sheet.scale).toBeNull();
    expect(sheet.questions).toBe(12);
    expect(sheet.items).toEqual([]);
    expect(sheet.computed_at).toBeNull();
  });
});
