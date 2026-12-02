import { describe, expect, it } from "vitest";
import { isCusip } from "../../lib/cusip";
import { sampleAssetTreasury, sampleLookup, BILL_CUSIP, TIPS_CUSIP } from "../../test/usTreasuryHandlers";
import {
  cleanCusip,
  couponText,
  cusipCheckDigit,
  cusipProblem,
  faceProblem,
  gapText,
  principalText,
  rateReading,
  sourceText,
  treasuryHeadline,
  yearsText,
  yieldKind,
} from "./usTreasuryStory";

describe("CUSIP", () => {
  it("o dígito verificador é o mesmo do servidor (e dos CUSIPs publicados)", () => {
    expect(cusipCheckDigit("91282CJN")).toBe(2);
    expect(cusipCheckDigit("03783310")).toBe(0);
    expect(cusipCheckDigit("9128")).toBeNull();
    expect(cusipCheckDigit("91282C-N")).toBeNull();
    for (const cusip of ["91282CJN2", "91282CRE3", "912797WJ2", "912810FD5"]) expect(cusipProblem(cusip)).toBeNull();
  });

  it("diz o que está errado: tamanho, caractere ou dígito", () => {
    expect(cusipProblem("91282CJN")).toBe("length");
    expect(cusipProblem("91282C-N2")).toBe("characters");
    expect(cusipProblem("91282CJN3")).toBe("check_digit");
    expect(cleanCusip(" 9128 2cjn2 ")).toBe("91282CJN2");
    expect(cusipProblem("9128 2cjn2")).toBeNull();
    expect(isCusip("91282CJN2")).toBe(true);
    expect(isCusip("AAPL")).toBe(false);
    expect(isCusip(null)).toBe(false);
  });

  it("o valor de face vai em múltiplos de US$ 100", () => {
    expect(faceProblem(5000)).toBeNull();
    expect(faceProblem(0)).toBeNull();
    expect(faceProblem(150)).toMatch(/múltiplos de US\$ 100/);
    expect(faceProblem(-100)).toMatch(/valor de face/);
  });
});

describe("a folha do Treasury", () => {
  it("o título diz quanto rende pelo preço de hoje; no TIPS, acima da inflação americana", () => {
    expect(treasuryHeadline(sampleAssetTreasury())).toBe("Rende 4,732% ao ano até 15/06/2029 pelo preço de hoje");
    expect(treasuryHeadline(sampleAssetTreasury(TIPS_CUSIP))).toBe(
      "Rende 2,85% ao ano acima da inflação americana até 15/07/2035 pelo preço de hoje",
    );
  });

  it("sem avaliação, diz o porquê", () => {
    const lookup = sampleLookup();
    expect(treasuryHeadline({ ...lookup, valuation: null, unavailable_reason: "matured" })).toBe(
      "Venceu em 15/06/2029: o principal volta e o resgate entra em Lançamentos",
    );
    expect(treasuryHeadline({ ...lookup, valuation: null, unavailable_reason: null })).toMatch(/Sem a curva/);
    expect(gapText("missing_index_ratio", lookup.security)).toMatch(/CPI de referência/);
    expect(gapText("out_of_range", lookup.security)).toMatch(/não fechou/);
  });

  it("o cupom, o tipo da taxa e o que a duration faz com o preço", () => {
    expect(couponText(sampleLookup().security)).toBe("4,50% ao ano, a cada seis meses");
    expect(couponText(sampleLookup(TIPS_CUSIP).security)).toMatch(/sobre o principal corrigido/);
    expect(couponText(sampleLookup(BILL_CUSIP).security)).toBe("Sem cupom (desconto)");
    expect(yieldKind("bill")).toBe("taxa de investimento");
    const valuation = sampleLookup().valuation;
    if (!valuation) throw new Error("fixture sem avaliação");
    expect(rateReading(valuation, "note")).toBe(
      "Pelo preço de hoje, 4,732% ao ano até o vencimento (em dólar). Se a taxa subir 1 ponto percentual, o preço cai perto de 2,33%; se cair 1 ponto, sobe perto disso.",
    );
    expect(rateReading({ ...valuation, modified_duration: null }, "note")).toMatch(/\(em dólar\)\.$/);
    expect(yearsText(1)).toBe("1,00 ano");
    expect(sourceText(valuation)).toBe("Preço pela curva par do Tesouro americano de 01/12/2026, com a taxa do prazo que falta.");
    expect(sourceText({ ...valuation, curve: "real", extrapolated: true })).toMatch(/curva real \(TIPS\).*fora da curva/);
  });

  it("o principal do TIPS no vencimento tem o piso da face", () => {
    expect(principalText(5043.5, 5000, "tips")).toMatch(/5\.043,50 \(corrigido\)/);
    expect(principalText(4900, 5000, "tips")).toMatch(/5\.000,00 \(piso da face\)/);
    expect(principalText(5000, 5000, "note")).toMatch(/5\.000,00$/);
  });
});
