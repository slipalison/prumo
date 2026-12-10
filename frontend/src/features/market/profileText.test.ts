import { describe, expect, it } from "vitest";
import type { ProfileSource } from "../../api/assetProfileTypes";
import {
  b3MissingText,
  classificationLevels,
  controlText,
  durationText,
  filerText,
  fiscalYearText,
  formerNameText,
  fundTypeText,
  incorporationText,
  listingSentence,
  locationText,
  registrarText,
  sentenceCase,
  siteLabel,
  situationText,
  sourcesText,
  usSourcesText,
} from "./profileText";

const found = (name: ProfileSource["name"], as_of: string): ProfileSource => ({ name, status: "found", as_of });

describe("A empresa: textos dos fatos", () => {
  it("controle acionário com e sem holding", () => {
    expect(controlText({ kind: "private", holding: false, source_text: "PRIVADO" })).toBe("Privado");
    expect(controlText({ kind: "state", holding: true, source_text: "ESTATAL HOLDING" })).toBe("Estatal, por holding");
    expect(controlText({ kind: "foreign", holding: false, source_text: "ESTRANGEIRO" })).toBe("Estrangeiro");
  });

  it("situação na CVM pelo mapa; fora dele, o texto da CVM em frase; sem CVM, nada", () => {
    expect(situationText({ situation: "operational", cvm_status: "ATIVO", issuer_status: "FASE OPERACIONAL" })).toBe("Ativa, em fase operacional");
    expect(situationText({ situation: "judicial_recovery", cvm_status: "ATIVO", issuer_status: "EM RECUPERAÇÃO JUDICIAL OU EQUIVALENTE" })).toBe(
      "Ativa, em recuperação judicial",
    );
    expect(situationText({ situation: "suspended", cvm_status: "SUSPENSO(A)", issuer_status: null })).toBe("Registro suspenso pela CVM");
    expect(situationText({ situation: "other", cvm_status: "ATIVO", issuer_status: "EM SITUAÇÃO ESPECIAL" })).toBe("Em situação especial");
    expect(situationText({ situation: null, cvm_status: null, issuer_status: null })).toBeNull();
    expect(sentenceCase("INVESTIDORES EM GERAL")).toBe("Investidores em geral");
  });

  it("escriturador: uma linha só quando é o mesmo banco", () => {
    expect(registrarText({ common: "Banco A", preferred: null, same: false })).toBe("Banco A");
    expect(registrarText({ common: "Banco A", preferred: "Banco A", same: true })).toBe("Banco A");
    expect(registrarText({ common: "Banco A", preferred: "Banco B", same: false })).toBe("Ações ON: Banco A · Ações PN: Banco B");
    expect(registrarText(null)).toBeNull();
  });

  it("segmento de listagem: a frase diz que regras valem, sem juízo", () => {
    expect(listingSentence("novo_mercado")).toBe(
      "Só ações com direito a voto (ON) e tag along de 100%: quem compra o controle paga a todos o mesmo preço por ação.",
    );
    for (const code of ["novo_mercado", "level_2", "level_1", "bovespa_mais", "bovespa_mais_level_2", "basic", "other"] as const) {
      expect(listingSentence(code)).not.toMatch(/melhor|mais segur|pior|recomend/i);
    }
  });

  it("classificação sem nível repetido e o site como se lê", () => {
    expect(classificationLevels({ sector: "Financeiro", subsector: "Bancos", segment: "Bancos" })).toEqual(["Financeiro", "Bancos"]);
    expect(classificationLevels(null)).toEqual([]);
    expect(siteLabel("https://www.forteindustria.example/")).toBe("forteindustria.example");
    expect(siteLabel("https://ri.exemplo.example/investidores/")).toBe("ri.exemplo.example/investidores");
  });

  it("o rodapé das fontes: B3 lida, CVM publicada; sem cadastro na B3, a CVM diz", () => {
    const sources = [found("b3", "2026-12-09T12:00:00Z"), found("cvm", "2026-12-08T06:00:00Z")];
    expect(sourcesText(sources)).toBe(
      "Fontes: cadastro de companhias da B3 (lido em 09/12/2026) e cadastro de companhias abertas da CVM (de 08/12/2026).",
    );
    expect(sourcesText([{ name: "b3", status: "missing", as_of: null }])).toBeNull();
    expect(b3MissingText("FORT3", [{ name: "b3", status: "missing", as_of: null }, found("cvm", "2026-12-08")])).toBe(
      "A B3 não tem o cadastro de FORT3; os dados abaixo vêm da CVM.",
    );
  });
});

describe("O fundo e A empresa dos EUA", () => {
  it("tipo e segmento, prazo e o rodapé do FII com o informe uma vez", () => {
    expect(fundTypeText({ type_by_balance: "brick", declared_segment: "Lajes Corporativas" })).toBe(
      "Tijolo pelo balanço · Segmento declarado: Lajes Corporativas",
    );
    expect(fundTypeText({ type_by_balance: null, declared_segment: null })).toBeNull();
    expect(durationText({ indefinite: true, until: null })).toBe("Indeterminado");
    expect(durationText({ indefinite: false, until: "2030-12-31" })).toBe("Até 31/12/2030");
    expect(sourcesText([found("b3", "2026-12-09T12:00:00Z"), found("cvm", "2026-10-31"), found("cvm_fund", "2026-10-31")], true)).toBe(
      "Fontes: informe mensal da CVM (de 31/10/2026) e cadastro de fundos da B3 (lido em 09/12/2026).",
    );
  });

  it("estado e sede como a SEC manda (código e maiúsculas), escritos como se leem", () => {
    expect(incorporationText("DE")).toBe("Delaware");
    expect(incorporationText("CA")).toBe("Califórnia");
    expect(incorporationText("Ontario")).toBe("Ontario");
    expect(incorporationText(null)).toBeNull();
    expect(locationText({ city: "SAN JOSE", state: "CA" })).toBe("San Jose, CA");
    expect(locationText({ city: "WINSTON-SALEM", state: "NC" })).toBe("Winston-Salem, NC");
    expect(locationText({ city: "Springfield", state: null })).toBe("Springfield");
  });

  it("ano fiscal, porte, nomes anteriores e a fonte de cada parte", () => {
    expect(fiscalYearText("0928")).toBe("setembro");
    expect(fiscalYearText("1231")).toBe("dezembro");
    expect(filerText("Large accelerated filer")).toBe("Grande emissor (large accelerated filer)");
    expect(filerText("Something else")).toBe("Something else");
    expect(formerNameText({ name: "Exemplo Computer, Inc.", until: "2007-01-04" })).toBe("Exemplo Computer, Inc. (até 2007)");
    expect(
      usSourcesText({
        sources: [found("sec", "2026-12-09T11:00:00Z"), found("yahoo", "2026-12-09T12:00:00Z")],
        company: {
          cik: "1",
          legal_name: "Exemplo Corp",
          sic: null,
          sic_description: null,
          exchanges: [],
          state_of_incorporation: null,
          business_location: null,
          fiscal_year_end: null,
          filer_category: null,
          former_names: [],
          website: { url: "https://exemplo.example", source: "yahoo" },
          employees: { count: 10, source: "yahoo", as_of: null },
          latest_annual: null,
          description: { text: "x", source: "yahoo", language: "en", as_of: null },
        },
      }),
    ).toBe("Fontes: cadastro da SEC (lido em 09/12/2026); descrição, funcionários e site do Yahoo Finance (09/12/2026).");
  });
});
