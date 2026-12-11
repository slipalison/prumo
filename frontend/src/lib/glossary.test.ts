import { describe, expect, it } from "vitest";
import { fold, GLOSSARY, GLOSSARY_GROUPS, glossaryEntry, glossaryHref, searchGlossary, termsIn } from "./glossary";

const ids = (label: string) => termsIn(label).map((entry) => entry.id);

describe("glossário", () => {
  it("cada termo tem chave única, grupo que existe e as duas frases", () => {
    const keys = GLOSSARY.map((entry) => entry.id);
    expect(new Set(keys).size).toBe(keys.length);
    const groups = new Set(GLOSSARY_GROUPS.map((group) => group.id));
    for (const entry of GLOSSARY) {
      expect(groups.has(entry.group), entry.id).toBe(true);
      expect(entry.id, entry.id).toMatch(/^[a-z0-9-]+$/);
      for (const sentence of [entry.what, entry.how]) {
        expect(sentence.length, entry.id).toBeGreaterThan(15);
        expect(sentence.length, entry.id).toBeLessThanOrEqual(190);
        expect(sentence.endsWith("."), entry.id).toBe(true);
      }
    }
    // Todo grupo tem ao menos um termo: a página não mostra título vazio.
    for (const group of groups) expect(GLOSSARY.some((entry) => entry.group === group)).toBe(true);
  });

  it("explica como ler, nunca o que fazer com o dinheiro", () => {
    const advice = /\b(compre|venda já|vale a pena comprar|hora de comprar|barat[oa]s?|car[oa]s?|oportunidade|recomendamos|você deve|evite|melhor ativo|pior ativo|saudável|doente)\b/i;
    for (const entry of GLOSSARY) {
      expect(`${entry.what} ${entry.how}`, entry.id).not.toMatch(advice);
    }
  });

  it("cobre as siglas que o dono citou e as que a tela usa", () => {
    for (const term of ["PM", "a.a.", "p.p.", "P/VP", "P/L", "DY", "Yield on cost", "ROE", "ROIC", "CAGR", "EBIT", "EBITDA", "CDI", "IPCA", "IFIX", "Ibovespa", "FII", "JCP", "DARF", "Volatilidade", "Correlação", "Maior queda", "Número mágico", "Isentômetro"]) {
      expect(GLOSSARY.some((entry) => entry.term === term), term).toBe(true);
    }
    expect(glossaryEntry("cotas")?.aliases).toContain("TWR");
    expect(glossaryEntry("nada")).toBeUndefined();
  });

  it("acha o termo num rótulo, como palavra inteira", () => {
    expect(ids("P/VP")).toEqual(["pvp"]);
    expect(ids("DY 12 meses")).toEqual(["dy"]);
    expect(ids("Volatilidade a.a.")).toEqual(["volatilidade", "aa"]);
    expect(ids("Queda máxima")).toEqual(["drawdown"]);
    expect(ids("Dív. líq./EBITDA")).toEqual(["divida-liquida"]);
    // Os rótulos curtos do rastreador levam ao mesmo termo do nome por extenso.
    expect(ids("Dív./EBITDA")).toEqual(["divida-liquida"]);
    expect(ids("Dív./PL")).toEqual(["divida-liquida"]);
    expect(ids("Marg. líq.")).toEqual(["margem"]);
    expect(ids("Marg. EBITDA")).toEqual(["margem"]);
    expect(ids("Margem líquida")).toEqual(["margem"]);
    expect(ids("Oscilação")).toEqual(["volatilidade"]);
    expect(ids("Preço médio")).toEqual(["pm"]);
    expect(ids("Vacância física")).toEqual(["vacancia"]);
    // No meio de outra palavra não é o termo.
    expect(ids("PMT")).toEqual([]);
    expect(ids("DYNAMO")).toEqual([]);
    expect(ids("Margens")).toEqual([]);
    // Sigla só vale com a caixa exata; palavra, com qualquer caixa.
    expect(ids("dy")).toEqual([]);
    expect(ids("VOLATILIDADE")).toEqual(["volatilidade"]);
  });

  it("palavra comum não é marcada sozinha num rótulo, mas está no glossário", () => {
    for (const label of ["Nota", "Classe", "Caixa", "Aporte", "Teto", "Proventos", "Rendimento ao ano", "Patrimônio", "Ativo", "Ativos"]) {
      expect(ids(label), label).toEqual([]);
    }
    expect(glossaryEntry("nota")?.what).toMatch(/peso que você dá/);
    // Texto sem termo nenhum.
    expect(ids("Quantidade")).toEqual([]);
    expect(ids("")).toEqual([]);
  });

  it("a grafia mais longa vence quando uma contém a outra", () => {
    // "Valor patrimonial por cota" é o VPA, não o P/VP nem dois termos.
    expect(ids("Valor patrimonial por cota")).toEqual(["vpa"]);
    expect(ids("Liquidez média diária")).toEqual(["liquidez"]);
  });

  it("a busca ignora acento e caixa, e põe a grafia exata na frente", () => {
    expect(fold("Correlação")).toBe("correlacao");
    expect(searchGlossary("correlacao")[0]?.id).toBe("correlacao");
    expect(searchGlossary("dy")[0]?.id).toBe("dy");
    expect(searchGlossary("ao ano")[0]?.id).toBe("aa");
    expect(searchGlossary("dividend").map((entry) => entry.id)).toContain("dy");
    // Pelo que o termo é, quando o nome não casa.
    expect(searchGlossary("inflação oficial").map((entry) => entry.id)).toEqual(["ipca"]);
    expect(searchGlossary("xyzzy")).toEqual([]);
    expect(searchGlossary("  ")).toHaveLength(GLOSSARY.length);
  });

  it("tem os termos do retorno no período, achados pelos outros nomes", () => {
    for (const term of ["Valorização", "Retorno total", "Contra a referência", "Data-base", "SMLL", "IDIV", "IBrX 100"]) {
      expect(GLOSSARY.some((entry) => entry.term === term), term).toBe(true);
    }
    expect(searchGlossary("retorno no período")[0]?.id).toBe("valorizacao");
    expect(searchGlossary("IBXX").map((entry) => entry.id)).toContain("ibrx100");
    expect(searchGlossary("small caps").map((entry) => entry.id)).toContain("smll");
    expect(searchGlossary("versus").map((entry) => entry.id)).toContain("contra-referencia");
    // Palavras comuns: no glossário, mas não marcadas sozinhas em qualquer rótulo.
    for (const id of ["valorizacao", "retorno-total", "contra-referencia", "data-base"]) {
      expect(glossaryEntry(id)?.auto, id).toBe(false);
    }
  });

  it("o endereço do termo abre o glossário nele", () => {
    expect(glossaryHref("dy")).toBe("#/tudo/glossario?termo=dy");
  });
});
