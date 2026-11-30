import { describe, expect, it } from "vitest";
import { formatAxisBRL, formatSignedBRL, formatSignedPercent, formatSignedPoints } from "./format";
import { createMoney, signedMoney, signedQuantity } from "./money";
import { direction, excessOver, percentOf, relationWord, tone } from "./story";

describe("direction", () => {
  it("diz o sentido e trata o quase zero como parado", () => {
    expect(direction(1.2)).toBe("up");
    expect(direction(-0.4)).toBe("down");
    expect(direction(0.001)).toBe("flat");
    expect(direction(null)).toBe("flat");
    expect(direction(undefined)).toBe("flat");
    expect(direction(Number.NaN)).toBe("flat");
    expect(direction(0.3, 0.5)).toBe("flat");
  });
});

describe("relationWord e tone", () => {
  it("escreve a comparação", () => {
    expect(relationWord("up")).toBe("acima");
    expect(relationWord("down")).toBe("abaixo");
    expect(relationWord("flat")).toBe("igual");
  });

  it("dá o tom pelo lado bom, e distância de meta não tem lado", () => {
    expect(tone("up", "up")).toBe("good");
    expect(tone("down", "up")).toBe("bad");
    expect(tone("down", "down")).toBe("good");
    expect(tone("up", "none")).toBe("neutral");
    expect(tone("flat", "up")).toBe("neutral");
  });
});

describe("percentOf", () => {
  it("é a razão em percentual, só com referência que subiu", () => {
    expect(percentOf(13.95, 14.6)).toBeCloseTo(95.55, 2);
    expect(percentOf(5, 0)).toBeNull();
    expect(percentOf(5, -1)).toBeNull();
    expect(percentOf(null, 10)).toBeNull();
    expect(percentOf(5, undefined)).toBeNull();
    expect(percentOf(Number.NaN, 10)).toBeNull();
  });
});

describe("formatadores com sinal", () => {
  it("percentual: sinal escrito, menos tipográfico e nada de +0,0%", () => {
    expect(formatSignedPercent(13.954, 2)).toBe("+13,95%");
    expect(formatSignedPercent(-0.4)).toBe("−0,4%");
    expect(formatSignedPercent(0.04)).toBe("0,0%");
    expect(formatSignedPercent(Number.NaN)).toBe("0,0%");
  });

  it("pontos percentuais", () => {
    expect(formatSignedPoints(34.8)).toBe("+34,8 p.p.");
    expect(formatSignedPoints(-0.53, 2)).toBe("−0,53 p.p.");
    expect(formatSignedPoints(0)).toBe("0,0 p.p.");
  });

  it("reais: sinal escrito e, com o olho fechado, só a máscara", () => {
    expect(formatSignedBRL(12)).toMatch(/^\+R\$\s12,00$/);
    expect(formatSignedBRL(-3)).toMatch(/^−R\$\s3,00$/);
    expect(formatSignedBRL(0.001)).toMatch(/^R\$\s0,00$/);
    expect(signedMoney(createMoney(false), -3)).toMatch(/^−R\$\s3,00$/);
    expect(signedMoney(createMoney(true), -3)).toBe("R$ ••••");
    expect(signedQuantity(createMoney(false), -400, false)).toBe("−400");
    expect(signedQuantity(createMoney(true), -400, false)).toBe(createMoney(true).quantity(-400, false));
  });
});

describe("formatAxisBRL", () => {
  it("marca de eixo sem centavo à toa", () => {
    expect(formatAxisBRL(750)).toMatch(/^R\$\s750$/);
    expect(formatAxisBRL(2.5)).toMatch(/^R\$\s2,50$/);
    expect(formatAxisBRL(2500)).toMatch(/^R\$\s2,5\smil$/);
    expect(createMoney(true).axis(750)).toBe("R$ ••••");
  });
});

describe("excessOver", () => {
  it("é a diferença composta, não a subtração", () => {
    expect(excessOver(13.95, 14.6)).toBeCloseTo(-0.5672, 3);
    expect(excessOver(17.2, 14.6)).toBeCloseTo(2.2688, 3);
    expect(excessOver(5, 5)).toBeCloseTo(0, 9);
  });

  it("sem um dos dois, ou com a referência que perdeu tudo, não compara", () => {
    expect(excessOver(null, 14.6)).toBeNull();
    expect(excessOver(13.95, undefined)).toBeNull();
    expect(excessOver(10, -100)).toBeNull();
    expect(excessOver(Number.NaN, 1)).toBeNull();
  });
});
