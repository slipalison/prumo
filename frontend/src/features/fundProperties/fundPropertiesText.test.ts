import { describe, expect, it } from "vitest";
import { formatArea, propertyAddress, propertyTitle, readableText, stateName } from "./fundPropertiesText";

describe("readableText", () => {
  it("passa o texto TODO EM CAIXA ALTA para Caixa Alta, sem mudar as palavras", () => {
    expect(readableText("ED. CONTINENTAL SQUARE FARIA LIMA")).toBe("Ed. Continental Square Faria Lima");
    expect(readableText("CONDOMÍNIO ILHA DO JORGE - 107E")).toBe("Condomínio Ilha do Jorge - 107E");
    expect(readableText("ANTÔNIO DE GODÓI")).toBe("Antônio de Godói");
  });

  it("deixa como está o código, a sigla sem vogal, o estado e o algarismo romano", () => {
    expect(readableText("NM_604_5")).toBe("NM_604_5");
    expect(readableText("CA12831")).toBe("CA12831");
    expect(readableText("BPS - BOTAFOGO PRAIA SHOPPING")).toBe("BPS - Botafogo Praia Shopping");
    expect(readableText("RUA DOS PINHEIROS, SÃO PAULO - SP")).toBe("Rua dos Pinheiros, São Paulo - SP");
    expect(readableText("EDIFÍCIO MONTE ALTO II")).toBe("Edifício Monte Alto II");
    expect(readableText("AV. DR. CARDOSO DE MELLO, 1855")).toBe("Av. Dr. Cardoso de Mello, 1855");
  });

  it("não toca no texto que já mistura maiúscula e minúscula", () => {
    expect(readableText("Shopping Iguatemi RJ")).toBe("Shopping Iguatemi RJ");
    expect(readableText("galpão logístico")).toBe("galpão logístico");
  });

  it("junta os espaços repetidos e os sem quebra", () => {
    expect(readableText("  Av. Menino Marcelo,   3800 ")).toBe("Av. Menino Marcelo, 3800");
    expect(readableText("")).toBe("");
  });
});

describe("propertyTitle e propertyAddress", () => {
  it("usa o nome, e o endereço embaixo só quando acrescenta", () => {
    const property = { name: "TORRE ALFA", address: "AV. EXEMPLO, 1000" };
    expect(propertyTitle(property)).toBe("Torre Alfa");
    expect(propertyAddress(property)).toBe("Av. Exemplo, 1000");
  });

  it("cai no endereço quando o fundo não deu nome, e não o repete", () => {
    const property = { name: "", address: "Rua A, 1" };
    expect(propertyTitle(property)).toBe("Rua A, 1");
    expect(propertyAddress(property)).toBeNull();
    expect(propertyTitle({ name: "", address: "" })).toBe("Imóvel sem nome");
  });

  it("não repete o endereço quando é igual ao nome, mesmo escrito de outro jeito", () => {
    expect(propertyAddress({ name: "Rua A, 1", address: "RUA A, 1" })).toBeNull();
    expect(propertyAddress({ name: "Rua A, 1", address: "Rua A, 1" })).toBeNull();
  });
});

describe("estados e área", () => {
  it("diz o nome do estado pela sigla", () => {
    expect(stateName("SP")).toBe("São Paulo");
    expect(stateName("DF")).toBe("Distrito Federal");
    expect(stateName("XX")).toBe("XX");
  });

  it("escreve a área em m² com separador de milhar", () => {
    expect(formatArea(56484.83)).toBe("56.485 m²");
    expect(formatArea(42)).toBe("42 m²");
    expect(formatArea(42.5)).toBe("42,5 m²");
  });
});
