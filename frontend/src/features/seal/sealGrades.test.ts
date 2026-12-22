import { describe, expect, it } from "vitest";
import type { SealGradeEntry } from "../../api/sealTypes";
import { fakeSeal, fakeSealSettings, setSealGrade } from "../../test/sealFake";
import { bare, criterionOf } from "../../test/sealSamples";
import {
  countsHint,
  coverageText,
  effectiveGrade,
  exceptionsText,
  fundRows,
  gradeAt,
  gradeIndex,
  gradeOriginText,
  gradesLeft,
  gradeStep,
  inheritedGrade,
  inheritedText,
  leftText,
  missingRows,
  noticeText,
  ownAssets,
  rowDetail,
  scopeReach,
  scopesOf,
  sectorRows,
  splitRows,
  taskFromGrades,
  taskFromSeals,
  taskSubtitle,
  taskTitle,
  winnerText,
  winningOver,
} from "./sealGrades";

const BANKS = "Financeiro|Intermediários Financeiros|Bancos";
const grades = (...list: SealGradeEntry[]) => gradeIndex(list);
const bank = () => scopesOf("DELT3", criterionOf("DELT3", "segment"), "company");
const sealsOf = (...symbols: string[]) => Object.fromEntries(symbols.map((symbol) => [symbol, fakeSeal(symbol)]));

describe("onde a nota vale", () => {
  it("empresa: setor, segmento e só ela; FII: segmento e só ele; sem lugar, só ele", () => {
    expect(bank().map((o) => [o.scope, o.key])).toEqual([["sector", "Financeiro"], ["segment", BANKS], ["asset", "DELT3"]]);
    expect(scopesOf("KNRI11", criterionOf("KNRI11", "segment"), "fund").map((o) => o.scope)).toEqual(["fund_segment", "asset"]);
    expect(scopesOf("ZZZZ3", bare("segment", "missing"), "company").map((o) => o.label)).toEqual(["Só ZZZZ3"]);
    expect(scopesOf("ZZZZ11", bare("segment", "missing"), "fund").map((o) => o.scope)).toEqual(["asset"]);
  });

  it("vale a mais específica: ativo, segmento, setor", () => {
    const all = grades(
      { scope: "sector", key: "Financeiro", grade: "perennial" },
      { scope: "segment", key: BANKS, grade: "intermediate" },
      { scope: "asset", key: "DELT3", grade: "unstable" },
    );
    expect(effectiveGrade(bank(), all)).toEqual({ scope: "asset", key: "DELT3", grade: "unstable" });
    expect(inheritedGrade(bank(), "asset", all)?.grade).toBe("intermediate");
    expect(inheritedGrade(bank(), "sector", all)).toBeNull();
    expect(winningOver(bank(), "sector", all)?.scope).toBe("asset");
    expect(winningOver(bank(), "asset", all)).toBeNull();
    expect(effectiveGrade(bank(), grades())).toBeNull();
    expect(gradeAt(all, "asset", "OUTR3")).toBeNull();
  });

  it("de onde a nota vem, em palavras", () => {
    expect(inheritedText({ scope: "sector", key: "Financeiro", grade: "perennial" })).toBe("Igual ao setor: Estável");
    expect(gradeOriginText({ scope: "sector", key: "Financeiro", grade: "perennial" })).toBe("Sua nota, pelo setor Financeiro");
    expect(gradeOriginText({ scope: "segment", key: BANKS, grade: "perennial" })).toBe("Sua nota, pelo segmento Bancos");
    expect(gradeOriginText({ scope: "asset", key: "DELT3", grade: "perennial" })).toBe("Sua nota, só para DELT3");
    expect(gradeOriginText({ scope: "fund_segment", key: "none", grade: "perennial" })).toBe("Sua nota, para os FIIs sem segmento declarado");
    expect(winnerText({ scope: "asset", key: "DELT3", grade: "unstable" })).toBe("Vale agora: Instável, a nota só de DELT3.");
    expect(winnerText({ scope: "segment", key: BANKS, grade: "perennial" })).toBe("Vale agora: Estável, a nota do segmento Bancos.");
  });

  it("quantos papéis a nota alcança, antes do toque", () => {
    const settings = fakeSealSettings();
    expect(scopeReach(settings, { scope: "sector", key: "Financeiro" })).toMatch(/^Financeiro: vale para \d+ ações do setor\.$/);
    expect(scopeReach(settings, { scope: "segment", key: BANKS })).toBe("Bancos: vale para 20 ações do segmento.");
    expect(scopeReach(settings, { scope: "asset", key: "DELT3" })).toBe("Vale só para DELT3.");
    expect(scopeReach(settings, { scope: "fund_segment", key: "Logística" })).toMatch(/^Logística: vale para \d+ FIIs do segmento\.$/);
    expect(scopeReach(settings, { scope: "fund_segment", key: "none" })).toMatch(/^Sem segmento declarado: vale para os \d+ FIIs nesse caso\.$/);
    // Um lugar que saiu do catálogo não inventa contagem.
    expect(scopeReach(settings, { scope: "sector", key: "Extinto" })).toBe("Extinto: vale para as ações do setor.");
    expect(scopeReach(settings, { scope: "fund_segment", key: "Extinto" })).toBe("Extinto: vale para os FIIs do segmento.");
    const bare = { ...settings, catalog: { sectors: [], fund_segments: [{ key: "none", name: null, count: 1 }] } };
    expect(scopeReach(bare, { scope: "fund_segment", key: "none" })).toContain("vale para o FII nesse caso.");
    expect(scopeReach({ ...bare, catalog: { sectors: [], fund_segments: [] } }, { scope: "fund_segment", key: "none" })).toContain("vale para os FIIs nesse caso.");
  });
});

describe("quanto falta", () => {
  const mine = ["FORT3", "ALFA4", "GAMA11", "DELT3", "FAKE11", "HGLG11", "TIJO11", "PAPL11", "FICB11"];

  it("uma nota por setor e uma por segmento de FII; quem não tem selo fica fora", () => {
    const seals = sealsOf(...mine);
    expect(ownAssets(seals).map((a) => a.symbol)).toEqual(["ALFA4", "DELT3", "FAKE11", "FORT3", "GAMA11", "HGLG11", "TIJO11"]);
    const task = taskFromSeals(seals);
    expect(task).toEqual({
      assets: 7,
      graded: 0,
      sectors: ["Utilidade Pública", "Financeiro", "Bens Industriais"],
      fundSegments: ["Logística", "Lajes Corporativas"],
      unclassified: [],
    });
    expect(gradesLeft(task)).toBe(5);
    expect(taskTitle(task)).toBe("Faltam 5 notas de segmento para os seus 7 ativos");
    expect(taskSubtitle(task, 58)).toBe("3 setores de empresa e 2 segmentos de FII, da sua carteira e dos seguidos. Sem a nota, o selo fica incompleto.");
    expect(noticeText(task)).toBe("Selo Prumo: faltam 5 notas de segmento na sua carteira, em 3 setores e 2 segmentos de FII.");
  });

  it("falta uma nota só: o aviso diz qual, sem prometer o selo completo", () => {
    const nothing = { assets: 7, graded: 6, sectors: [], fundSegments: [], unclassified: [] };
    const lead = "Selo Prumo: falta 1 nota de segmento na sua carteira,";
    expect(noticeText({ ...nothing, sectors: ["Financeiro"] })).toBe(`${lead} a do setor Financeiro.`);
    expect(noticeText({ ...nothing, fundSegments: ["Logística"] })).toBe(`${lead} a de Logística, nos FIIs.`);
    expect(noticeText({ ...nothing, fundSegments: ["none"] })).toBe(`${lead} a dos FIIs sem segmento declarado.`);
    expect(noticeText({ ...nothing, unclassified: ["AAAA4"] })).toBe(`${lead} a de AAAA4, que a B3 não classifica.`);
    // Com um ativo só, a frase é a mesma: o que se conta é a carteira.
    expect(noticeText({ ...nothing, assets: 1, graded: 0, sectors: ["Financeiro"] })).toBe(`${lead} a do setor Financeiro.`);
  });

  it("pelas notas da tela, o título responde no toque", () => {
    const own = ownAssets(sealsOf("ALFA4", "FORT3"));
    const one = taskFromGrades(own, grades({ scope: "sector", key: "Utilidade Pública", grade: "perennial" }));
    expect(taskTitle(one)).toBe("Falta 1 nota de segmento para os seus 2 ativos");
    const done = taskFromGrades(own, grades({ scope: "sector", key: "Utilidade Pública", grade: "perennial" }, { scope: "asset", key: "FORT3", grade: "unstable" }));
    expect(taskTitle(done)).toBe("Os seus 2 ativos têm nota de segmento");
    expect(taskSubtitle(done, 58)).toBe("O que falta abaixo é de empresas e FIIs que você não tem nem segue.");
  });

  it("um ativo só, nenhum ativo e a empresa sem classificação", () => {
    const task = { assets: 1, graded: 0, sectors: ["Financeiro"], fundSegments: [], unclassified: [] };
    expect(taskTitle(task)).toBe("Falta 1 nota de segmento para o seu ativo");
    expect(taskTitle({ ...task, graded: 1, sectors: [] })).toBe("O seu ativo tem nota de segmento");
    const none = { ...task, assets: 0, sectors: [] };
    expect(taskTitle(none)).toBe("Dê a nota de cada setor e de cada segmento");
    expect(taskSubtitle(none, 58)).toMatch(/^58 notas cobrem a B3 inteira/);
    expect(leftText({ ...task, sectors: [], unclassified: ["ZZZZ3"] })).toBe("1 ação sem classificação na B3");
    const loose = [{ symbol: "ZZZZ3", kind: "company" as const, criterion: bare("segment", "missing") }];
    expect(taskFromGrades(loose, grades())).toMatchObject({ sectors: [], unclassified: ["ZZZZ3"] });
  });

  it("as linhas que faltam são as do título, menos as ações sem classificação", () => {
    const own = [...ownAssets(sealsOf("FORT3", "ALFA4", "GAMA11", "HGLG11", "TRXF11")), { symbol: "ZZZZ3", kind: "company" as const, criterion: bare("segment", "missing") }];
    const start = taskFromGrades(own, grades());
    expect(missingRows(start)).toEqual(new Set(["sector:Bens Industriais", "sector:Utilidade Pública", "fund_segment:Logística", "fund_segment:none"]));
    expect(missingRows(start).size).toBe(gradesLeft(start) - start.unclassified.length);
    // Um dos dois ativos do setor com nota só dele: o outro continua sem nenhuma, e a linha também.
    const half = taskFromGrades(own, grades({ scope: "asset", key: "ALFA4", grade: "unstable" }));
    expect(missingRows(half).has("sector:Utilidade Pública")).toBe(true);
    const both = taskFromGrades(own, grades({ scope: "asset", key: "ALFA4", grade: "unstable" }, { scope: "asset", key: "GAMA11", grade: "unstable" }));
    expect(missingRows(both).has("sector:Utilidade Pública")).toBe(false);
  });

  it("a cobertura da B3 inteira", () => {
    setSealGrade("sector", "Outros", "unstable");
    expect(coverageText(fakeSealSettings())).toMatch(/^Na B3 inteira: 12 de \d+ ações e 0 de \d+ FIIs com nota\.$/);
  });
});

describe("a linha do filtro do Rastreador", () => {
  const none = { companies: 385, companies_graded: 0, funds: 209, funds_graded: 0 };

  it("com zero notas, por que quase tudo está Incompleto", () => {
    const start = { text: "Sem a sua nota de segmento, o selo só chega a Incompleto ou a Não atende.", toGrades: true };
    expect(countsHint("stocks", none)).toEqual(start);
    // Os FIIs têm a conta deles: notas de setor não os cobrem.
    expect(countsHint("funds", { ...none, companies_graded: 385 })).toEqual(start);
  });

  it("com parte dada, o que se conta e quantos ainda faltam", () => {
    expect(countsHint("stocks", { ...none, companies_graded: 120 })).toEqual({
      text: "Quantos papéis em todas as ações, antes dos outros filtros. Dos 385 que podem ter selo, 265 estão sem a sua nota de segmento e só chegam a Incompleto ou a Não atende.",
      toGrades: true,
    });
    expect(countsHint("funds", { ...none, funds_graded: 208 })).toEqual({
      text: "Quantos papéis em todos os FIIs, antes dos outros filtros. Dos 209 que podem ter selo, 1 está sem a sua nota de segmento e só chega a Incompleto ou a Não atende.",
      toGrades: true,
    });
  });

  it("com todas dadas, ou enquanto as notas não chegam, só o que se conta", () => {
    const only = { text: "Quantos papéis em todas as ações, antes dos outros filtros.", toGrades: false };
    expect(countsHint("stocks", { ...none, companies_graded: 385 })).toEqual(only);
    expect(countsHint("stocks", undefined)).toEqual(only);
  });
});

describe("as linhas de nota", () => {
  const { catalog } = fakeSealSettings();
  const own = ownAssets(sealsOf("FORT3", "ALFA4", "GAMA11", "FAKE11", "HGLG11", "BTLG11", "TRXF11"));

  it("os setores da pessoa primeiro, com os códigos na linha", () => {
    const { mine, others } = splitRows(sectorRows(catalog.sectors, own));
    expect(mine.map((r) => r.name)).toEqual(["Bens Industriais", "Utilidade Pública"]);
    expect(rowDetail(mine[1] as never, grades())).toMatch(/^\d+ ações · seus: ALFA4, GAMA11$/);
    expect(others.length).toBe(catalog.sectors.length - 2);
    const finance = others.find((r) => r.name === "Financeiro");
    expect(finance && rowDetail(finance, grades())).toMatch(/^\d+ ações$/);
    expect(finance?.segments[0] && rowDetail(finance.segments[0], grades())).toBe("Intermediários Financeiros · 20 ações, como DELT3 e BANF4");
  });

  it("os FIIs: o que não declara é o último, com a explicação", () => {
    const rows = fundRows(catalog.fund_segments, own);
    const last = rows.at(-1);
    expect(last?.key).toBe("none");
    expect(last && rowDetail(last, grades())).toMatch(/FIIs em que o administrador não diz o segmento\. A nota vale para todos eles\. Seus: TRXF11\.$/);
    const unowned = fundRows(catalog.fund_segments, []).at(-1);
    expect(unowned && rowDetail(unowned, grades())).toMatch(/A nota vale para todos eles\.$/);
  });

  it("mais de quatro ativos na linha viram “e mais N”", () => {
    const row = sectorRows(catalog.sectors, [])[0];
    expect(row && rowDetail({ ...row, own: ["A3", "B3", "C3", "D3", "E3", "F3"] }, grades())).toContain("seus: A3, B3, C3, D3 e mais 2");
  });

  it("o ativo com nota só dele sai marcado na linha", () => {
    const only = grades({ scope: "asset", key: "ALFA4", grade: "unstable" }, { scope: "asset", key: "TRXF11", grade: "unstable" });
    const sector = sectorRows(catalog.sectors, own).find((r) => r.key === "Utilidade Pública");
    expect(sector && rowDetail(sector, only)).toMatch(/ações · seus: ALFA4 \(nota própria\), GAMA11$/);
    const none = fundRows(catalog.fund_segments, own).at(-1);
    expect(none && rowDetail(none, only)).toMatch(/Seus: TRXF11 \(nota própria\)\.$/);
  });

  it("a contagem é de papéis, a palavra é “ação”: ON e PN da mesma empresa valem dois", () => {
    const row = sectorRows(catalog.sectors, [])[0];
    expect(row && rowDetail({ ...row, count: 1 }, grades())).toBe("1 ação");
    const one = { ...fakeSealSettings(), catalog: { sectors: [{ name: "Outros", count: 1, segments: [] }], fund_segments: [] } };
    expect(scopeReach(one, { scope: "sector", key: "Outros" })).toBe("Outros: vale para 1 ação do setor.");
  });

  it("segmentos com nota própria", () => {
    const row = sectorRows(catalog.sectors, []).find((r) => r.key === "Financeiro");
    if (!row) throw new Error("sem o setor");
    const segment = { scope: "segment", key: BANKS, grade: "unstable" } as const;
    expect(exceptionsText(row, grades())).toBe("");
    expect(exceptionsText(row, grades(segment))).toBe("1 de 6 segmentos com nota própria");
    expect(exceptionsText(row, grades(segment, { scope: "sector", key: "Financeiro", grade: "perennial" }))).toBe("1 segmento com nota própria");
  });
});

describe("a mudança e a volta", () => {
  it("o Desfazer devolve a nota de antes, ou tira a que não havia", () => {
    const index = grades({ scope: "sector", key: "Financeiro", grade: "perennial" });
    expect(gradeStep(index, "sector", "Financeiro", "unstable")).toEqual({
      patch: { scope: "sector", key: "Financeiro", grade: "unstable" },
      undo: { scope: "sector", key: "Financeiro", grade: "perennial" },
      before: "Estável",
    });
    expect(gradeStep(index, "asset", "DELT3", "unstable").undo.grade).toBeNull();
    expect(gradeStep(index, "asset", "DELT3", "unstable").before).toBe("sem nota");
  });
});
