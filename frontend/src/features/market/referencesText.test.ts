import { describe, expect, it } from "vitest";
import type { FundReferences } from "../../api/priceReferencesTypes";
import { formatBRL } from "../../lib/format";
import { defaultMarket } from "../../test/referencesFixtures";
import {
  bazinGapText,
  ceilingLine,
  combinedNote,
  countText,
  distanceText,
  fundTargetText,
  fundYieldGapText,
  fundYours,
  gapLine,
  grahamGapText,
  grahamSourceText,
  HOW_TO_READ_FUND,
  HOW_TO_READ_STOCK,
  missingValueText,
  navGapText,
  referencesTitle,
  scaleSummary,
  stockYours,
  windowLabel,
  windowSpoken,
} from "./referencesText";

const ADVICE = /barat|caro|desconto|oportunidade|upside|preço justo|margem de segurança|compr/i;

describe("título-conclusão das referências (D1.12)", () => {
  const bazin = (value: number | null) => ({ name: "Bazin", value });
  const graham = (value: number | null) => ({ name: "Graham", value });

  it("as duas: o preço é o sujeito, uma casa, acima e abaixo", () => {
    expect(referencesTitle({ symbol: "FORT3", price: 42, refs: [bazin(35.53), graham(44.73)] })).toBe(
      "FORT3 está 18,2% acima do Bazin e 6,1% abaixo do Graham",
    );
  });

  it("diferença abaixo de 0,05% é estar no valor", () => {
    expect(referencesTitle({ symbol: "FORT3", price: 44.73, refs: [bazin(null), graham(44.74)] })).toBe("FORT3 está no valor do Graham; sem Bazin");
    expect(distanceText(0.04)).toBe("no valor");
  });

  it("só uma, nenhuma, em leitura e sem preço", () => {
    expect(referencesTitle({ symbol: "FORT3", price: 42, refs: [bazin(null), graham(44.73)] })).toBe("FORT3 está 6,1% abaixo do Graham; sem Bazin");
    expect(referencesTitle({ symbol: "FORT3", price: 42, refs: [bazin(null), graham(null)] })).toBe("FORT3 sem Bazin e sem Graham hoje");
    expect(referencesTitle({ symbol: "FORT3", price: 42, refs: [bazin(null), graham(null)], reading: true })).toBe("Referências de preço de FORT3 em leitura");
    expect(referencesTitle({ symbol: "FORT3", price: null, refs: [bazin(35.53), graham(44.73)] })).toBe("Referências de preço de FORT3");
  });

  it("FII e REIT", () => {
    expect(
      referencesTitle({
        symbol: "TIJO11",
        price: 105.43,
        refs: [
          { name: "VP", value: 109.82 },
          { name: "Rendimento", value: 103.07 },
        ],
      }),
    ).toBe("TIJO11 está 4,0% abaixo do VP e 2,3% acima do Rendimento");
    expect(referencesTitle({ symbol: "XREIT", price: 53.87, refs: [bazin(48.1), graham(null)], notApplicable: "Graham não vale para REIT" })).toBe(
      "XREIT está 12,0% acima do Bazin; Graham não vale para REIT",
    );
  });
});

describe("estados sem dado (D1.17), com o número que causou o não à vista", () => {
  const ctx = { symbol: "FORT3", money: formatBRL };

  it("Graham: prejuízo, patrimônio negativo, unit, sem balanço e em leitura", () => {
    expect(grahamGapText("loss", { ...ctx, eps: -0.42 })).toBe(
      `A empresa teve prejuízo nos últimos 12 meses (LPA de ${formatBRL(-0.42)}): a raiz de um número negativo não existe.`,
    );
    expect(grahamGapText("negative_equity", { ...ctx, bvps: -1.1 })).toBe(`Patrimônio líquido negativo (VPA de ${formatBRL(-1.1)}).`);
    expect(grahamGapText("unit", ctx)).toMatch(/^O preço da unit é de uma cesta de ações/);
    expect(grahamGapText("no_fundamentals", ctx)).toBe("O Prumo ainda não tem os balanços de FORT3 na CVM.");
    expect(grahamGapText("fundamentals_pending", ctx)).toBe("Lendo os balanços de FORT3 na CVM; aparece na próxima leitura.");
    expect(grahamGapText("fundamentals_pending", { ...ctx, filings: "SEC" })).toBe("Lendo os balanços de FORT3 na SEC; aparece na próxima leitura.");
    expect(grahamGapText("not_for_reit", ctx)).toMatch(/depreciação dos imóveis.*P\/FFO em Fundamentos/);
  });

  it("Bazin: sem dividendos, em leitura e sem histórico no Yahoo", () => {
    expect(bazinGapText("no_dividends", ctx)).toBe("FORT3 não pagou dividendos nos últimos 5 anos.");
    expect(bazinGapText("dividends_pending", ctx)).toBe("Lendo o histórico de dividendos de FORT3; aparece em alguns minutos.");
    expect(bazinGapText("no_dividends", { ...ctx, noHistory: true })).toBe("O Yahoo não tem o histórico de dividendos de FORT3.");
  });

  it("FII: VP sem informe ou com patrimônio negativo; Rendimento por cada motivo", () => {
    const fii = { symbol: "TIJO11", money: formatBRL };
    expect(navGapText("fundamentals_pending", fii)).toBe("O informe mensal da CVM de TIJO11 ainda não foi lido.");
    expect(navGapText("negative_equity", { ...fii, reportDate: "2026-10-31" })).toBe("Patrimônio zero ou negativo no informe de 31/10/2026.");
    expect(fundYieldGapText("unknown_fund_type", fii)).toMatch(/^O tipo do fundo \(tijolo, papel, híbrido\) ainda é desconhecido/);
    expect(fundYieldGapText("no_composition", fii)).toBe("Falta a composição da carteira do fundo, que pondera o alvo.");
    expect(fundYieldGapText("no_market_rate", fii)).toMatch(/^Falta o juro real do Tesouro/);
    expect(fundYieldGapText("no_dividends", fii)).toBe("TIJO11 não pagou proventos nos últimos 12 meses.");
  });

  it("Pelas duas sem nenhuma, com uma e com as duas", () => {
    expect(combinedNote({ lowest: null, other: { name: "Graham", value: null } })).toBe("Nenhuma das duas referências tem valor hoje.");
    expect(combinedNote({ lowest: { name: "Graham", value: 44.73 }, other: { name: "Bazin", value: null } })).toBe("Só o Graham (sem Bazin).");
    expect(
      combinedNote({ lowest: { name: "Bazin", value: 48.1 }, other: { name: "Graham", value: null }, notApplicable: "Graham não vale para REIT" }),
    ).toBe("Só o Bazin (Graham não vale para REIT).");
    expect(combinedNote({ lowest: { name: "Bazin", value: 35.53 }, other: { name: "Graham", value: 44.73 } })).toMatch(/^O menor dos dois: o Bazin\./);
  });

  it("o valor que falta diz se é leitura, regra ou falta de dado; sem preço, a distância diz isso", () => {
    expect(missingValueText("loss")).toBe("sem valor");
    expect(missingValueText("dividends_pending")).toBe("em leitura");
    expect(missingValueText("not_for_reit")).toBe("não vale");
    expect(gapLine(null, 35.53)).toBe("sem preço de hoje para comparar");
    expect(gapLine(42, 35.53)).toBe("hoje 18,2% acima");
    expect(gapLine(42, null)).toBeNull();
  });
});

describe("a régua, as janelas e as contas", () => {
  it("o resumo do leitor de tela traz o preço, cada distância e a escala", () => {
    const summary = scaleSummary({
      price: 42,
      priceText: "R$ 42,00",
      refs: [
        { name: "Bazin", value: 35.53, text: "R$ 35,53" },
        { name: "Graham", value: 44.73, text: "R$ 44,73" },
      ],
      maxText: "R$ 50,00",
      zeroText: "R$ 0,00",
    });
    expect(summary).toBe("Hoje R$ 42,00: 18,2% acima do Bazin (R$ 35,53) e 6,1% abaixo do Graham (R$ 44,73). Escala de R$ 0,00 a R$ 50,00.");
    expect(scaleSummary({ price: null, priceText: "", refs: [{ name: "VP", value: 10, text: "R$ 10,00" }], maxText: "R$ 10", zeroText: "R$ 0" })).toBe(
      "Sem preço de hoje para comparar. VP R$ 10,00. Escala de R$ 0 a R$ 10.",
    );
  });

  it("cada janela tem o nome curto do mês em que termina (P-b)", () => {
    const window = { from: "2021-12-31", to: "2022-12-31", amount: 1.9 };
    expect(windowLabel(window)).toBe("dez/22");
    expect(windowSpoken(window)).toBe("12 meses até dez/2022");
  });

  it("quantidades da conta ficam curtas", () => {
    expect(countText(1_200_000_000)).toBe("1,2 bi");
    expect(countText(11_234_567)).toBe("11,2 mi");
    expect(countText(2_000_000_000)).toBe("2 bi");
    expect(countText(850)).toBe("850");
  });

  it("o alvo de cada tipo de FII, com os números de hoje", () => {
    const market = defaultMarket();
    const target = (percent: number, brick: number | null, paper: number | null, brickWeight: number) => ({
      percent,
      brick,
      paper,
      brick_weight: brickWeight,
      paper_weight: 1 - brickWeight,
    });
    const fund = (type: FundReferences["fund_type"], percent: number, weights = 1): Pick<FundReferences, "fund_type" | "composition" | "fund_yield"> => ({
      fund_type: type,
      composition: type === "hybrid" ? { brick: 0.5, paper: 0.3, funds: 0.2 } : null,
      fund_yield: { value: 1, gap: null, dividends_12m: 1, target: target(percent, 9.62, 13.07, weights) },
    });
    expect(fundTargetText(fund("brick", 9.62), market)).toBe(
      "Alvo do tijolo: juro real 7,12% (Tesouro IPCA+ com Juros Semestrais 2037, em 19/11/2026) + o seu prêmio de 2,5 p.p. = 9,62%.",
    );
    expect(fundTargetText(fund("paper", 13.07, 0), market)).toBe("Alvo do papel: CDI de 12 meses 14,20% × 0,85 = 12,07% + o seu prêmio de 1,0 p.p. = 13,07%.");
    expect(fundTargetText(fund("hybrid", 10.0, 0.6), market)).toBe(
      "Alvo do híbrido: 60% tijolo (9,62%) + 40% papel (13,07%) = 10,00%, pela carteira do fundo (50% imóveis, 30% recebíveis, 20% cotas de FII; as cotas contam metade para cada lado).",
    );
    expect(fundTargetText(fund("fund_of_funds", 11.35, 0.5), market)).toBe(
      "Alvo do fundo de fundos: a média do tijolo (9,62%) e do papel (13,07%) = 11,35%; os fundos de baixo não são conhecidos.",
    );
  });

  it("de onde vêm o LPA e o VPA, na B3 e nos EUA", () => {
    expect(grahamSourceText({ periodEnd: "2026-09-30", shares: 1_200_000_000, market: "b3" })).toBe(
      "Lucro e patrimônio dos controladores dos últimos 12 meses até 30/09/2026 (balanços da CVM), divididos por 1,2 bi de ações (B3). 22,5 é 15 × 1,5: o preço em que P/L × P/VP dá 22,5.",
    );
    expect(grahamSourceText({ periodEnd: "2026-09-26", shares: null, market: "us", epsBasis: "annual" })).toMatch(/^LPA diluído do último ano fiscal até 26\/09\/2026/);
  });
});

describe("como ler (D1.18)", () => {
  it("o seu número da ação traduz a distância em rendimento e múltiplo", () => {
    expect(stockYours({ price: 42, average: 2.13, target: 6, eps: 3.5, bvps: 25.4 })).toBe(
      "Ao preço de hoje, a média de dividendos rende 5,07% ao ano (o seu alvo é 6%), e P/L × P/VP dá 19,8 (a fórmula usa 22,5).",
    );
    // Sem lucro, só o rendimento; sem preço, nada.
    expect(stockYours({ price: 42, average: 2.13, target: 6, eps: -1, bvps: 25.4 })).toBe(
      "Ao preço de hoje, a média de dividendos rende 5,07% ao ano (o seu alvo é 6%).",
    );
    expect(stockYours({ price: null, average: 2.13, target: 6, eps: 3.5, bvps: 25.4 })).toBeUndefined();
  });

  it("o seu número do FII: o rendimento de 12 meses e o P/VP", () => {
    const fund: FundReferences = {
      fund_type: "brick",
      composition: null,
      nav: { value: 109.82, gap: null, net_assets: 1, shares: 1, as_of: "2026-10-31", price_to_book: 0.96 },
      fund_yield: { value: 137.21, gap: null, dividends_12m: 9.91, target: { percent: 9.62, brick: 9.62, paper: null, brick_weight: 1, paper_weight: 0 } },
      combined: { value: 109.82, gap: null, source: "nav" },
    };
    expect(fundYours({ price: 105.43, fund })).toBe("Ao preço de hoje, os proventos de 12 meses rendem 9,40% ao ano (o alvo do tijolo é 9,62%), e o P/VP é 0,96.");
  });

  it("nenhuma linha fixa dá conselho", () => {
    for (const text of [...Object.values(HOW_TO_READ_STOCK), ...Object.values(HOW_TO_READ_FUND)]) expect(text).not.toMatch(ADVICE);
  });
});

describe("a linha do teto (D1.16): sem impor", () => {
  const base = { symbol: "FORT3", allScope: false, money: formatBRL };

  it("fora da carteira e em Todas, nenhuma ação", () => {
    expect(ceilingLine({ ...base, inPortfolio: false, ceiling: null })).toEqual({
      text: "Teto: só para ativo da carteira, e só se você quiser (sem teto, um destes métodos ou um valor seu).",
      action: null,
    });
    expect(ceilingLine({ ...base, inPortfolio: true, allScope: true, ceiling: null })).toEqual({ text: "Escolha a carteira para mudar o teto.", action: null });
  });

  it("na carteira: sem teto, por método, valor próprio e método sem valor", () => {
    expect(ceilingLine({ ...base, inPortfolio: true, ceiling: null })).toEqual({ text: "Sem teto.", action: "choose" });
    expect(ceilingLine({ ...base, inPortfolio: true, ceiling: { method: "graham", value: 44.73, unavailable_reason: null } }).text).toBe(
      `Seu teto: Graham · ${formatBRL(44.73)}`,
    );
    expect(ceilingLine({ ...base, inPortfolio: true, ceiling: { method: "manual", value: 40, unavailable_reason: null } }).text).toBe(
      `Seu teto: valor próprio · ${formatBRL(40)}`,
    );
    expect(ceilingLine({ ...base, inPortfolio: true, ceiling: { method: "graham", value: null, unavailable_reason: "loss" } }).text).toBe(
      "Seu teto: Graham, sem valor hoje (prejuízo). FORT3 fica fora do aporte até o método voltar a ter valor ou você trocar o teto.",
    );
    // A unit pelo Graham: o mesmo motivo da Análise e do aporte, na linha curta.
    expect(ceilingLine({ ...base, symbol: "GAMA11", inPortfolio: true, ceiling: { method: "graham", value: null, unavailable_reason: "unit" } }).text).toBe(
      "Seu teto: Graham, sem valor hoje (Graham não vale para unit). GAMA11 fica fora do aporte até o método voltar a ter valor ou você trocar o teto.",
    );
  });

  it("nos EUA, o teto é por valor próprio e as fórmulas são só referência", () => {
    const line = ceilingLine({ ...base, symbol: "XMPL", inPortfolio: true, ceiling: { method: "manual", value: 180, unavailable_reason: null }, money: () => "US$ 180,00", us: true });
    expect(line).toEqual({
      text: "Seu teto: valor próprio · US$ 180,00. Nos EUA o teto é por valor próprio; Bazin e Graham aparecem aqui só como referência.",
      action: "change",
    });
  });
});
