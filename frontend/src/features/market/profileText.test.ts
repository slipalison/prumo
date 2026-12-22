import { describe, expect, it } from "vitest";
import type { ProfileSource, SourceStatus } from "../../api/assetProfileTypes";
import {
  classificationLevels,
  controlText,
  descriptionSourceText,
  durationText,
  emptyFactText,
  filerText,
  fiscalYearText,
  formerNameText,
  fundSource,
  fundTypeText,
  incorporationText,
  listingSentence,
  locationText,
  noDescriptionText,
  noOtherCodesText,
  noticeText,
  type ProfileKind,
  registrarText,
  searchingText,
  sentenceCase,
  siteLabel,
  situationText,
  sourcesText,
  unavailableText,
  usSourcesText,
} from "./profileText";

type SourceName = ProfileSource["name"];

const found = (name: SourceName, as_of: string): ProfileSource => ({ name, status: "found", as_of });
const inState = (name: SourceName, status: SourceStatus): ProfileSource => ({ name, status, as_of: null });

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

  it("o rodapé das fontes: B3 lida, CVM publicada; só o que foi lido", () => {
    const sources = [found("b3", "2026-12-09T12:00:00Z"), found("cvm", "2026-12-08T06:00:00Z")];
    expect(sourcesText(sources)).toBe(
      "Fontes: cadastro de companhias da B3 (lido em 09/12/2026) e cadastro de companhias abertas da CVM (de 08/12/2026).",
    );
    expect(sourcesText([{ name: "b3", status: "missing", as_of: null }])).toBeNull();
    expect(sourcesText([inState("b3", "failed"), found("cvm", "2026-12-08T06:00:00Z")])).toBe("Fontes: cadastro de companhias abertas da CVM (de 08/12/2026).");
  });
});

const STATES: SourceStatus[] = ["found", "missing", "pending", "failed", "disabled"];

describe("O fato vazio: o que a fonte não diz e o que não foi lido", () => {
  it.each([
    ["b3", "pela B3", "na B3"],
    ["cvm", "pela CVM", "na CVM"],
    ["cvm_fund", "pela CVM", "na CVM"],
    ["sec", "pela SEC", "na SEC"],
    ["yahoo", "pelo Yahoo Finance", "no Yahoo Finance"],
  ] as const)("%s: cada estado com o seu texto", (name, by, at) => {
    expect(STATES.map((status) => emptyFactText([inState(name, status)], name))).toEqual([
      `Não informado ${by}`,
      `Não informado ${by}`,
      `Ainda não lido ${at}`,
      `Não lido ${at}`,
      `Não lido ${at}`,
    ]);
  });

  it("fonte que não veio ou estado desconhecido: na dúvida, não afirma", () => {
    expect(emptyFactText([], "b3")).toBe("Não lido na B3");
    expect(emptyFactText([inState("b3", "throttled" as SourceStatus)], "b3")).toBe("Não lido na B3");
    expect(noOtherCodesText([])).toBe("Não lido na B3");
  });

  it("duas fontes: vale a primeira sem leitura; com as duas lidas, nenhuma informa", () => {
    const us = (sec: SourceStatus, yahoo: SourceStatus) => emptyFactText([inState("sec", sec), inState("yahoo", yahoo)], "sec", "yahoo");
    expect(us("found", "failed")).toBe("Não lido no Yahoo Finance");
    expect(us("pending", "found")).toBe("Ainda não lido na SEC");
    expect(us("disabled", "failed")).toBe("Não lido na SEC");
    expect(us("found", "missing")).toBe("Não informado pela SEC nem pelo Yahoo Finance");
  });

  it("os textos próprios só valem com a fonte lida", () => {
    expect(STATES.map((status) => noOtherCodesText([inState("b3", status)]))).toEqual([
      "Nenhum outro código na B3",
      "Não informado pela B3",
      "Ainda não lido na B3",
      "Não lido na B3",
      "Não lido na B3",
    ]);
    expect(noDescriptionText([inState("sec", "found"), inState("yahoo", "missing")])).toBe("Sem descrição na SEC nem no Yahoo Finance");
    expect(noDescriptionText([inState("sec", "found"), inState("yahoo", "failed")])).toBe("Não lido no Yahoo Finance");
    expect(noDescriptionText([inState("sec", "pending"), inState("yahoo", "pending")])).toBe("Ainda não lido na SEC");
  });

  it("FII: sem o informe achado, quem responde é o informe; com ele, a parte cadastral", () => {
    const text = (cvm: SourceStatus, cvmFund: SourceStatus) => {
      const sources = [inState("cvm", cvm), inState("cvm_fund", cvmFund)];
      return emptyFactText(sources, fundSource(sources));
    };
    expect(text("missing", "pending")).toBe("Não informado pela CVM");
    expect(text("pending", "pending")).toBe("Ainda não lido na CVM");
    expect(text("found", "pending")).toBe("Ainda não lido na CVM");
    expect(text("found", "failed")).toBe("Não lido na CVM");
  });

  it("a linha da descrição do Yahoo só fala da SEC com a SEC lida", () => {
    const description = { text: "x", source: "yahoo", language: "en", as_of: null } as const;
    expect(descriptionSourceText(description, true)).toBe("Descrição do Yahoo Finance, em inglês (a SEC não traz descrição).");
    expect(descriptionSourceText(description, false)).toBe("Descrição do Yahoo Finance, em inglês.");
    expect(descriptionSourceText({ ...description, language: "pt" }, true)).toBe("Descrição do Yahoo Finance (a SEC não traz descrição).");
    expect(descriptionSourceText({ ...description, language: "pt" }, false)).toBe("Descrição do Yahoo Finance.");
    expect(descriptionSourceText({ ...description, source: "sec" }, true)).toBeNull();
  });
});

describe("O aviso no topo: o porquê, uma vez", () => {
  /** As outras fontes da página, já lidas: só a do caso fala. */
  const READ: Record<ProfileKind, SourceName[]> = { company: ["b3", "cvm"], fund: ["b3", "cvm", "cvm_fund"], us: ["sec", "yahoo"] };
  const notice = (kind: ProfileKind, name: SourceName, status: SourceStatus, waiting = false) =>
    noticeText({ symbol: "FORT3", kind, waiting, sources: READ[kind].map((other) => inState(other, other === name ? status : "found")) });

  it.each<[ProfileKind, SourceName, string, string, string]>([
    [
      "company",
      "b3",
      "A leitura do cadastro de FORT3 na B3 falhou. O Prumo tenta de novo sozinho, de hora em hora.",
      "O cadastro de FORT3 na B3 ainda não foi lido.",
      "A leitura da B3 está desligada neste servidor.",
    ],
    [
      "company",
      "cvm",
      "A leitura do cadastro de FORT3 na CVM falhou. O Prumo tenta de novo sozinho.",
      "O cadastro de FORT3 na CVM ainda não foi lido.",
      "A leitura da CVM está desligada neste servidor.",
    ],
    [
      "fund",
      "cvm",
      "A leitura do informe mensal da CVM de FORT3 falhou. O Prumo tenta de novo sozinho.",
      "O informe mensal da CVM de FORT3 ainda não foi lido.",
      "A leitura do informe mensal da CVM está desligada neste servidor.",
    ],
    [
      "fund",
      "cvm_fund",
      "A leitura da parte cadastral do informe mensal da CVM falhou. O Prumo tenta de novo sozinho.",
      "A parte cadastral do informe mensal da CVM ainda não foi lida.",
      "A leitura da parte cadastral do informe mensal da CVM está desligada neste servidor.",
    ],
    [
      "us",
      "sec",
      "A leitura do cadastro de FORT3 na SEC falhou. O Prumo tenta de novo sozinho.",
      "O cadastro de FORT3 na SEC ainda não foi lido.",
      "A leitura da SEC está desligada neste servidor.",
    ],
    [
      "us",
      "yahoo",
      "A leitura do cadastro de FORT3 no Yahoo Finance falhou. O Prumo tenta de novo sozinho, de hora em hora.",
      "O cadastro de FORT3 no Yahoo Finance ainda não foi lido.",
      "A leitura do Yahoo Finance está desligada neste servidor.",
    ],
  ])("%s, %s: falhou, ainda não lido e desligada; lida, nada", (kind, name, failed, pending, disabled) => {
    expect(notice(kind, name, "failed")).toBe(failed);
    expect(notice(kind, name, "pending")).toBe(pending);
    expect(notice(kind, name, "disabled")).toBe(disabled);
    expect(notice(kind, name, "found")).toBeNull();
  });

  it("enquanto a página espera, só as leituras que ela pediu estão sendo buscadas", () => {
    expect(notice("company", "b3", "pending", true)).toBe("Buscando o cadastro de FORT3 na B3; costuma aparecer em até dois minutos.");
    expect(notice("us", "sec", "pending", true)).toBe("Buscando o cadastro de FORT3 na SEC; costuma aparecer em até dois minutos.");
    // A CVM chega pela rodada diária, e o FII não pede nada ao abrir.
    expect(notice("company", "cvm", "pending", true)).toBe("O cadastro de FORT3 na CVM ainda não foi lido.");
    expect(notice("fund", "cvm_fund", "pending", true)).toBe("A parte cadastral do informe mensal da CVM ainda não foi lida.");
    const both = [inState("sec", "pending"), inState("yahoo", "pending")];
    const text = "Buscando o cadastro de XMPL na SEC e no Yahoo Finance; costuma aparecer em até dois minutos.";
    expect(searchingText({ symbol: "XMPL", kind: "us", sources: both })).toBe(text);
    expect(noticeText({ symbol: "XMPL", kind: "us", sources: both, waiting: true })).toBe(text);
  });

  it("mais de uma fonte sem leitura: uma frase por fonte, na ordem B3, CVM; no FII, o informe conta uma vez", () => {
    expect(
      noticeText({ symbol: "NOVO11", kind: "fund", waiting: false, sources: [inState("cvm_fund", "pending"), inState("cvm", "pending"), inState("b3", "pending")] }),
    ).toBe("O cadastro de NOVO11 na B3 ainda não foi lido. O informe mensal da CVM de NOVO11 ainda não foi lido.");
    expect(noticeText({ symbol: "XMPL", kind: "us", waiting: true, sources: [inState("sec", "pending"), inState("yahoo", "failed")] })).toBe(
      "Buscando o cadastro de XMPL na SEC; costuma aparecer em até dois minutos. A leitura do cadastro de XMPL no Yahoo Finance falhou. O Prumo tenta de novo sozinho, de hora em hora.",
    );
  });

  it("fonte que respondeu sem o papel: só a B3 com a CVM lida tem aviso", () => {
    expect(notice("company", "b3", "missing")).toBe("A B3 não tem o cadastro de FORT3; os dados abaixo vêm da CVM.");
    expect(notice("company", "cvm", "missing")).toBeNull();
    expect(notice("us", "sec", "missing")).toBeNull();
    expect(notice("us", "yahoo", "missing")).toBeNull();
  });

  it("SEC desligada: com o cadastro guardado, diz que é o da última leitura; sem ele, só que está desligada", () => {
    const us = (sec: SourceStatus) => noticeText({ symbol: "XMPL", kind: "us", waiting: false, secDisabled: true, sources: [inState("sec", sec), inState("yahoo", "found")] });
    expect(us("found")).toBe("A leitura da SEC está desligada neste servidor: o cadastro abaixo é o da última leitura.");
    expect(us("disabled")).toBe("A leitura da SEC está desligada neste servidor.");
  });

  it("nenhuma fonte achada: 'Sem cadastro' só com todas lidas", () => {
    const none = (kind: ProfileKind, sources: ProfileSource[]) => unavailableText({ symbol: "BETA3", kind, sources });
    expect(none("company", [inState("b3", "missing"), inState("cvm", "missing")])).toBe("Sem cadastro de BETA3 na B3 nem na CVM.");
    expect(none("fund", [inState("b3", "missing"), inState("cvm", "missing"), inState("cvm_fund", "pending")])).toBe("Sem cadastro de BETA3 na B3 nem na CVM.");
    expect(none("us", [inState("sec", "missing"), inState("yahoo", "missing")])).toBe("Sem cadastro de BETA3 na SEC nem no Yahoo Finance.");
    expect(none("company", [inState("b3", "failed"), inState("cvm", "missing")])).toBe(
      "A CVM não tem o cadastro de BETA3. A leitura do cadastro de BETA3 na B3 falhou. O Prumo tenta de novo sozinho, de hora em hora.",
    );
    expect(none("us", [inState("sec", "disabled"), inState("yahoo", "missing")])).toBe(
      "O Yahoo Finance não tem o cadastro de BETA3. A leitura da SEC está desligada neste servidor.",
    );
    expect(none("fund", [inState("b3", "pending"), inState("cvm", "pending"), inState("cvm_fund", "pending")])).toBe(
      "O cadastro de BETA3 na B3 ainda não foi lido. O informe mensal da CVM de BETA3 ainda não foi lido.",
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
