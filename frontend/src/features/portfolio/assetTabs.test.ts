import { describe, expect, it } from "vitest";
import type { Asset } from "../../api/types";
import { assetTabs, openingTab, parseAssetTab } from "./assetTabs";
import { markedIds, markedPieces as splitTerms } from "../../lib/termPieces";
import { compositionAnswer } from "./portfolioStory";

type Target = Pick<Asset, "asset_class" | "symbol" | "listed_on_b3" | "treasury">;
const asset = (over: Partial<Target>): Target => ({ asset_class: "br_stocks", symbol: "ITSA4", listed_on_b3: true, treasury: false, ...over });

describe("abas da folha do ativo", () => {
  it("cada ativo tem Posição, Nota e Lançamentos; o resto, onde a parte tem fonte", () => {
    expect(assetTabs(asset({}))).toEqual(["posicao", "nota", "lancamentos", "movimento", "selo", "fundamentos", "proventos", "noticias"]);
    expect(assetTabs(asset({ asset_class: "br_reits", symbol: "KNRI11" }))).toEqual([
      "posicao",
      "nota",
      "lancamentos",
      "movimento",
      "selo",
      "fundamentos",
      "proventos",
      "noticias",
      "imoveis",
    ]);
    // Tesouro, renda fixa por valor e cripto fora da B3: só as três de todos.
    expect(assetTabs(asset({ asset_class: "fixed_income", symbol: "TD-IPCA-2035", listed_on_b3: false, treasury: true }))).toEqual([
      "posicao",
      "nota",
      "lancamentos",
    ]);
    expect(assetTabs(asset({ asset_class: "fixed_income", symbol: null, listed_on_b3: false }))).toEqual(["posicao", "nota", "lancamentos"]);
    expect(assetTabs(asset({ asset_class: "crypto", symbol: "BTC", listed_on_b3: false }))).toEqual(["posicao", "nota", "lancamentos"]);
    // Ação de fora paga provento, mas não tem fundamentos da CVM nem notícias pelo ticker da B3.
    expect(assetTabs(asset({ asset_class: "intl_stocks", symbol: "VOO", listed_on_b3: false }))).toEqual(["posicao", "nota", "lancamentos", "proventos"]);
  });

  it("o endereço só aceita aba que existe; a que abre é a pedida, ou Nota para dar nota, ou Posição", () => {
    expect(parseAssetTab("imoveis")).toBe("imoveis");
    expect(parseAssetTab("selo")).toBe("selo");
    expect(parseAssetTab("Imóveis")).toBeNull();
    expect(parseAssetTab(null)).toBeNull();
    const stock = assetTabs(asset({}));
    expect(openingTab(stock, "fundamentos", false)).toBe("fundamentos");
    expect(openingTab(stock, "imoveis", false)).toBe("posicao");
    expect(openingTab(stock, null, true)).toBe("nota");
    expect(openingTab(stock, "lancamentos", true)).toBe("lancamentos");
  });
});

describe("termos numa frase pronta", () => {
  const marks = [
    { word: "teto", id: "teto" },
    { word: "nota", id: "nota" },
  ];

  it("marca a primeira ocorrência de cada termo, como palavra inteira, sem caixa", () => {
    expect(splitTerms("Teto e nota: o teto vale antes da nota", marks)).toEqual([
      { text: "Teto", id: "teto" },
      " e ",
      { text: "nota", id: "nota" },
      ": o teto vale antes da nota",
    ]);
    expect(splitTerms("arquiteto anotado", marks)).toEqual(["arquiteto anotado"]);
    expect(splitTerms("em p.p.; até 0,5 p.p.", [{ word: "p.p.", id: "pp" }])).toEqual(["em ", { text: "p.p.", id: "pp" }, "; até 0,5 p.p."]);
  });

  it("diz quais termos marcou, para o resto do bloco não marcar de novo", () => {
    expect(markedIds(splitTerms("sem nota", marks))).toEqual(["nota"]);
    expect(markedIds(splitTerms("nada aqui", marks))).toEqual([]);
  });
});

describe("a resposta da Composição", () => {
  it("conta os ativos com valor, as classes e a maior classe com a fatia", () => {
    expect(
      compositionAnswer([
        { assetClass: "fixed_income", value: 700 },
        { assetClass: "br_stocks", value: 200 },
        { assetClass: "br_stocks", value: 100 },
        { assetClass: "crypto", value: 0 },
      ]),
    ).toBe("3 ativos em 2 classes; Renda Fixa é a maior, com 70,0% da carteira");
  });

  it("uma classe só, um ativo só e nenhum valor", () => {
    expect(compositionAnswer([{ assetClass: "br_reits", value: 10 }, { assetClass: "br_reits", value: 5 }])).toBe(
      "2 ativos, todos em Fundos Imobiliários",
    );
    expect(compositionAnswer([{ assetClass: "br_reits", value: 10 }])).toBe("1 ativo, em Fundos Imobiliários");
    expect(compositionAnswer([{ assetClass: "br_reits", value: 0 }])).toBeNull();
    expect(compositionAnswer([])).toBeNull();
  });
});
