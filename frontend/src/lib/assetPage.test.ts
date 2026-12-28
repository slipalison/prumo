import { describe, expect, it } from "vitest";
import type { AssetQuestionnaire } from "../api/types";
import { assetHref, assetPage, assetPath, assetSheetHref, pagelessKind, sameTicker, type PageAsset } from "./assetPage";

const asset = (over: Partial<PageAsset>): PageAsset => ({
  id: "a1",
  symbol: "FORT3",
  asset_class: "br_stocks",
  listed_on_b3: true,
  treasury: false,
  tax_instrument_default: "stock",
  questionnaire: questionnaire(null),
  ...over,
});

const questionnaire = (etf: AssetQuestionnaire["etf"]): AssetQuestionnaire => ({
  kind: "stocks",
  checklists: ["stocks"],
  why: "class",
  chosen: null,
  etf,
  venue: "b3",
  options: ["stocks"],
  offer: false,
  lending: null,
});

const etf = (venue: "b3" | "bdr" | "us") => questionnaire({ venue, evidence: "b3_list", fund_name: null, suggested: null });

describe("assetPage", () => {
  it.each<[string, Partial<PageAsset>, string]>([
    ["ação da B3", {}, "#/mercado/ativo/FORT3"],
    ["unit da B3", { symbol: "FORT11" }, "#/mercado/ativo/FORT11"],
    ["papel com número no emissor", { symbol: "F4KE3" }, "#/mercado/ativo/F4KE3"],
    ["fundo imobiliário", { symbol: "GAMA11", asset_class: "br_reits", tax_instrument_default: "real_estate_fund" }, "#/mercado/ativo/GAMA11"],
    ["ação dos EUA", { symbol: "XMPL", asset_class: "intl_stocks", listed_on_b3: false, tax_instrument_default: "unsupported" }, "#/mercado/ativo/XMPL"],
    ["classe B de ação dos EUA", { symbol: "xmp.b", asset_class: "intl_stocks", listed_on_b3: false, tax_instrument_default: "unsupported" }, "#/mercado/ativo/XMP.B"],
    ["REIT", { symbol: "XREIT", asset_class: "us_reits", listed_on_b3: false, tax_instrument_default: "unsupported" }, "#/mercado/ativo/XREIT"],
    ["ETF dos EUA", { symbol: "XETF", asset_class: "intl_stocks", listed_on_b3: false, tax_instrument_default: "unsupported", questionnaire: etf("us") }, "#/mercado/ativo/XETF"],
    ["servidor de antes do questionário de ETF", { questionnaire: undefined }, "#/mercado/ativo/FORT3"],
  ])("%s tem página", (_, over, page) => {
    expect(assetPage(asset(over))).toBe(page);
    expect(assetHref(asset(over))).toBe(page);
    expect(pagelessKind(asset(over))).toBeNull();
  });

  it.each<[string, Partial<PageAsset>, ReturnType<typeof pagelessKind>]>([
    ["ETF da B3 em Ações Nacionais", { symbol: "FAKE11", tax_instrument_default: "etf" }, "etf"],
    ["ETF que só a lista da B3 reconhece", { symbol: "FAKE11", questionnaire: etf("b3") }, "etf"],
    ["ETF da B3 numa classe internacional", { symbol: "FAKE11", asset_class: "intl_stocks", tax_instrument_default: "etf" }, "etf"],
    ["ETF da B3 numa classe internacional, lido como BDR pelo instrumento", { symbol: "FAKE11", asset_class: "intl_stocks", tax_instrument_default: "bdr", questionnaire: etf("b3") }, "etf"],
    ["ETF de renda fixa da B3", { symbol: "FAKE11", asset_class: "fixed_income", tax_instrument_default: "unsupported" }, "etf"],
    ["ETF de bitcoin da B3", { symbol: "FAKE11", asset_class: "crypto", tax_instrument_default: "etf" }, "etf"],
    ["BDR", { symbol: "FAKE34", asset_class: "intl_stocks", tax_instrument_default: "bdr" }, "bdr"],
    ["BDR de ETF", { symbol: "FAKE39", asset_class: "intl_stocks", tax_instrument_default: "etf", questionnaire: etf("bdr") }, "bdr"],
    ["Fiagro", { symbol: "FAKE11", asset_class: "br_reits", tax_instrument_default: "agribusiness_fund" }, "agribusiness_fund"],
    // "BTC" também é código de papel nos EUA: o link abriria outro ativo.
    ["cripto", { symbol: "BTC", asset_class: "crypto", listed_on_b3: false, tax_instrument_default: "crypto" }, "crypto"],
    ["Tesouro Direto", { symbol: "TD-IPCA-20350515", asset_class: "fixed_income", listed_on_b3: false, treasury: true, tax_instrument_default: "unsupported" }, "fixed_income"],
    ["Treasury americano", { symbol: "912810TM0", asset_class: "intl_fixed_income", listed_on_b3: false, treasury: true, tax_instrument_default: "unsupported" }, "fixed_income"],
    ["renda fixa por valor", { symbol: null, asset_class: "fixed_income", listed_on_b3: false, tax_instrument_default: "unsupported" }, "fixed_income"],
    ["renda fixa internacional por valor", { symbol: null, asset_class: "intl_fixed_income", listed_on_b3: false, tax_instrument_default: "unsupported" }, "fixed_income"],
    // Na dúvida, sem página: o formato do código levaria à página errada.
    ["código da B3 cadastrado como dos EUA", { symbol: "FAKE11", asset_class: "intl_stocks", listed_on_b3: false, tax_instrument_default: "unsupported" }, "other"],
    ["código que não é de página da B3", { symbol: "FORT3F" }, "other"],
  ])("%s não tem página e leva à folha", (_, over, kind) => {
    const one = asset(over);
    expect(assetPage(one)).toBeNull();
    expect(assetHref(one)).toBe(assetSheetHref(one));
    expect(pagelessKind(one)).toBe(kind);
  });

  it("a folha é pelo ticker, ou pelo id sem ticker", () => {
    expect(assetSheetHref({ id: "a1", symbol: "FAKE11" })).toBe("#/carteira?ativo=FAKE11");
    expect(assetSheetHref({ id: "a1", symbol: null })).toBe("#/carteira?ativo=a1");
  });

  it("o mesmo papel em outra caixa e na grafia da SEC", () => {
    expect(sameTicker("FORT3", "fort3")).toBe(true);
    expect(sameTicker("XMP.B", "XMP-B")).toBe(true);
    expect(sameTicker("FORT3", "FORT4")).toBe(false);
    expect(sameTicker(null, "FORT3")).toBe(false);
  });

  it("o caminho da página é em maiúsculas, sem o #/", () => {
    expect(assetPath("fort3")).toBe("mercado/ativo/FORT3");
  });
});
