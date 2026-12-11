import { describe, expect, it } from "vitest";
import { ASSET_CLASSES } from "./types";
import { assetCriteriaOf as sheetOf, CANDIDATE_SEEDS, candidatesPage, DEFAULT_SETTINGS, payerOf, studyOf as studyRows } from "../test/basketFake";
import { wireAssetCriteria, wireBasketFromCounts, wireCandidatesPage, wireCriteria, wireStudyOf } from "../test/basketWire";
import { assetCriteriaOf, basketMembersOf, candidatesPageOf, originOf, rowCriteriaOf, scaleOf, studyOf } from "./basketAdapter";
import { OPEN_FILTER, paysIncome, type RulerFilter, type RulerSort } from "./basketTypes";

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
      { asset_class: "br_reits", share: 60, members: 5, outside: 3, total: 365 },
      { asset_class: "br_stocks", share: 40, members: 0, outside: 0, total: 458 },
    ]);
    expect(wire.outside).toBe(3);
    expect(basketMembersOf(wire)).toEqual([
      { asset_class: "br_reits", members: 5, outside: 3, total: 365 },
      { asset_class: "br_stocks", members: 0, outside: 0, total: 458 },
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

  it("o servidor de antes (sem payer, matched e facets): tudo o que veio passa, e as contagens ficam vazias", () => {
    const page = candidatesPage("br_stocks", CANDIDATE_SEEDS.br_stocks, DEFAULT_SETTINGS, null, false);
    const old = { ...wireCandidatesPage(page, false), matched: undefined, facets: undefined };
    const adapted = candidatesPageOf({ ...old, rows: old.rows.map((row) => ({ ...row, payer: undefined })) });
    expect(adapted.matched).toBe(page.total);
    expect(adapted.facets).toBeNull();
    expect(adapted.rows.every((r) => r.payer === null)).toBe(true);
  });
});

describe("a régua filtrada e paginada do banco falso (o contrato de 2026-12-09)", () => {
  const ruler = (filter: Partial<RulerFilter>, income = false, page = 1, pageSize = 50, sort: RulerSort | null = null) =>
    candidatesPage("br_stocks", CANDIDATE_SEEDS.br_stocks, DEFAULT_SETTINGS, "g-1", income, { filter: { ...OPEN_FILTER, ...filter }, page, pageSize, sort });

  it("payer segue a regra do servidor: paga, novo, parou, nunca pagou, sem dado", () => {
    const of = (symbol: string) => {
      const seed = Object.values(CANDIDATE_SEEDS)
        .flat()
        .find((s) => s.symbol === symbol);
      if (!seed) throw new Error(`sem semente ${symbol}`);
      return payerOf(seed);
    };
    expect(of("ITSA4")).toBe("pays");
    expect(of("NOVO11")).toBe("young");
    expect(of("RECU3")).toBe("stopped");
    expect(of("BOVX11")).toBe("never_paid");
    expect(of("NOVA3")).toBe("unknown");
    expect(paysIncome("young")).toBe(true);
    expect(paysIncome("unknown")).toBe(false);
  });

  it("decisão do dono 3: no objetivo de renda, quem não paga sai da cesta (nunca pagou e sem dado também)", () => {
    const rows = candidatesPage("br_stocks", CANDIDATE_SEEDS.br_stocks, DEFAULT_SETTINGS, "g-1", true).rows;
    expect(rows.find((r) => r.symbol === "BOVX11")?.excluded_reason).toBe("stopped");
    expect(rows.filter((r) => r.selected).every((r) => paysIncome(r.payer))).toBe(true);
    // Fora do objetivo de renda, a regra da cesta não muda: o ETF que nunca pagou entra.
    expect(candidatesPage("br_stocks", CANDIDATE_SEEDS.br_stocks, DEFAULT_SETTINGS, null, false).rows.find((r) => r.symbol === "BOVX11")?.selected).toBe(true);
  });

  it("decisão do dono 2: sem nenhum Não filtra a lista, mas membro e carteira ficam, e as contagens são da classe inteira", () => {
    const page = ruler({ answers: "without_no" });
    expect(page.total).toBe(13);
    expect(page.rows.every((r) => r.no === 0 || r.selected || r.in_portfolio)).toBe(true);
    expect(page.rows.map((r) => r.symbol)).toEqual(expect.arrayContaining(["FORT3", "ITSA4"]));
    expect(page.matched).toBe(page.rows.length);
    // O chip conta o que ele manteria: os sem Não, mais membros e carteira (contrato da frente A).
    expect(page.facets).toMatchObject({ total: 13, members: 5, in_portfolio: 1, without_no: page.matched });
    expect(page.matched).toBeGreaterThan(page.rows.filter((r) => r.no === 0).length);
    // A regra da cesta não muda com o filtro.
    expect(page.members).toBe(ruler({}).members);
  });

  it("pagam proventos não tem exceção: o membro que nunca pagou some", () => {
    const page = ruler({ payer: "paying" });
    expect(page.rows.some((r) => r.symbol === "BOVX11")).toBe(false);
    expect(page.rows.every((r) => paysIncome(r.payer))).toBe(true);
    expect(page.matched).toBe(page.facets?.paying);
  });

  it("carteira, situação, motivo, busca e ordem", () => {
    expect(ruler({ holding: "in" }).rows.map((r) => r.symbol)).toEqual(["ITSA4"]);
    expect(ruler({ holding: "out" }).matched).toBe(12);
    expect(ruler({ status: "members" }).rows.every((r) => r.selected)).toBe(true);
    expect(ruler({ status: "excluded" }).rows.some((r) => r.selected)).toBe(false);
    expect(ruler({ reason: "negative_calculable_score" }).rows.map((r) => r.symbol)).toEqual(["BETA3"]);
    expect(ruler({ q: "alfa" }).rows.map((r) => r.symbol)).toEqual(["ALFA4", "ALFA3"]);
    expect(ruler({ q: "ALFA" }, false, 1, 50, { sort: "symbol", direction: "asc" }).rows.map((r) => r.symbol)).toEqual(["ALFA3", "ALFA4"]);
    // A ordem da regra: os membros pela posição, depois os outros pelo ticker.
    const rule = ruler({}).rows;
    expect(rule.slice(0, 5).every((r) => r.selected)).toBe(true);
  });

  it("a ordem pedida vem antes da página: a página 2 continua a ordem de todas as linhas, e o nulo fica no fim nos dois sentidos", () => {
    const desc = { sort: "adherence", direction: "desc" as const };
    const first = ruler({}, false, 1, 5, desc).rows;
    const second = ruler({}, false, 2, 5, desc).rows;
    const last = first.at(-1)?.adherence_percent ?? null;
    const next = second[0]?.adherence_percent ?? null;
    if (last !== null && next !== null) expect(next).toBeLessThanOrEqual(last);
    for (const direction of ["asc", "desc"] as const) {
      const all = ruler({}, false, 1, 50, { sort: "adherence", direction }).rows.map((r) => r.adherence_percent);
      const firstNull = all.indexOf(null);
      if (firstNull >= 0) expect(all.slice(firstNull).every((v) => v === null)).toBe(true);
    }
    // Texto em ordem natural, como o servidor (BOVA9 antes de BOVA10).
    const symbols = ruler({}, false, 1, 50, { sort: "symbol", direction: "asc" }).rows.map((r) => r.symbol);
    expect(symbols).toEqual([...symbols].sort(new Intl.Collator("pt-BR", { sensitivity: "base", numeric: true }).compare));
    // A ordem da regra ao contrário é a da regra invertida.
    expect(ruler({}, false, 1, 50, { sort: "rule", direction: "desc" }).rows.map((r) => r.symbol)).toEqual(
      ruler({}).rows.map((r) => r.symbol).reverse(),
    );
  });

  it("a página corta depois do filtro; matched conta antes da página", () => {
    const first = ruler({}, false, 1, 5);
    const third = ruler({}, false, 3, 5);
    expect(first.rows).toHaveLength(5);
    expect(third.rows).toHaveLength(3);
    expect(first.matched).toBe(13);
    expect(third.page).toBe(3);
    expect(new Set([...first.rows, ...ruler({}, false, 2, 5).rows, ...third.rows].map((r) => r.symbol)).size).toBe(13);
  });

  it("os motivos de fora em facets, do mais comum ao menos", () => {
    const facets = ruler({}, true).facets;
    expect(facets?.reasons.reduce((s, r) => s + r.count, 0)).toBeGreaterThan(0);
    expect(facets?.reasons.map((r) => r.key)).toEqual(expect.arrayContaining(["stopped", "no_calculable_score"]));
  });

  it("filtros e página voltam iguais do fio", () => {
    const page = ruler({ answers: "without_no", payer: "paying" }, true, 1, 3);
    expect(candidatesPageOf(wireCandidatesPage(page, true))).toEqual({ ...page, as_of: null });
  });
});

