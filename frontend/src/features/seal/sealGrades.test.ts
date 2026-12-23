import { describe, expect, it } from "vitest";
import type { SealGrade, SealGradeEntry } from "../../api/sealTypes";
import { fakeSeal, fakeSealSettings, gradeEveryFundSegment, setSealGrade, setSealScenario } from "../../test/sealFake";
import { bare, criterionOf } from "../../test/sealSamples";
import {
  backText,
  beforeText,
  besideCalculatedText,
  countsHint,
  coverageText,
  effectiveGrade,
  fundRows,
  gradeAt,
  gradeIndex,
  gradeOriginText,
  gradesLeft,
  gradeStep,
  gradeWithOrigin,
  inheritedGrade,
  inheritedText,
  keptText,
  missingRows,
  noGradeReason,
  noticeText,
  ownAssets,
  ownTitle,
  rowDetail,
  scopeReach,
  scopesOf,
  sectorCountsText,
  sectorCoverText,
  sectorRows,
  splitRows,
  stillText,
  stockGrades,
  stockGradesText,
  taskFromGrades,
  taskFromSeals,
  taskHref,
  taskParts,
  taskSubtitle,
  taskSummary,
  taskTitle,
  winnerText,
  winningOver,
  type OwnAsset,
} from "./sealGrades";
import { SEAL_ASSETS_HREF, SEAL_COMPARE_HREF, SEAL_FUNDS_HREF, SEAL_GRADES_HREF } from "./sealLinks";

const BANKS = "Financeiro|Intermediários Financeiros|Bancos";
const MOTORS = "Bens Industriais|Máquinas e Equipamentos|Motores, Compressores e Outros";
const POWER = "Utilidade Pública|Energia Elétrica|Energia Elétrica";
const grades = (...list: SealGradeEntry[]) => gradeIndex(list);
const fort = () => criterionOf("FORT3", "segment");
const fortScopes = () => scopesOf("FORT3", fort(), "company");
const sealsOf = (...symbols: string[]) => Object.fromEntries(symbols.map((symbol) => [symbol, fakeSeal(symbol)]));
const sector = (grade: SealGrade): SealGradeEntry => ({ scope: "sector", key: "Bens Industriais", grade });
const segment = (grade: SealGrade): SealGradeEntry => ({ scope: "segment", key: MOTORS, grade });
const only = (grade: SealGrade, key = "FORT3"): SealGradeEntry => ({ scope: "asset", key, grade });

describe("qual nota vale", () => {
  it("empresa: setor, segmento e só ela; FII: segmento e só ele; sem lugar, só ele", () => {
    expect(fortScopes().map((o) => [o.scope, o.key])).toEqual([["sector", "Bens Industriais"], ["segment", MOTORS], ["asset", "FORT3"]]);
    expect(scopesOf("KNRI11", criterionOf("KNRI11", "segment"), "fund").map((o) => o.scope)).toEqual(["fund_segment", "asset"]);
    expect(scopesOf("SOLO3", criterionOf("SOLO3", "segment"), "company").map((o) => o.label)).toEqual(["Só SOLO3"]);
    expect(scopesOf("ZZZZ11", bare("segment", "missing"), "fund").map((o) => o.scope)).toEqual(["asset"]);
  });

  it("a da pessoa vence a calculada, e entre as dela a mais específica", () => {
    const { calculated } = fort();
    expect(effectiveGrade(fortScopes(), grades(), calculated)).toEqual({ scope: "calculated", grade: "perennial" });
    expect(effectiveGrade(fortScopes(), grades(sector("unstable")), calculated)).toEqual({ scope: "sector", key: "Bens Industriais", grade: "unstable" });
    const all = grades(sector("perennial"), segment("intermediate"), only("unstable"));
    expect(effectiveGrade(fortScopes(), all, calculated)).toEqual({ scope: "asset", key: "FORT3", grade: "unstable" });
    expect(winningOver(fortScopes(), "sector", all)?.scope).toBe("asset");
    expect(winningOver(fortScopes(), "asset", all)).toBeNull();
    expect(effectiveGrade(fortScopes(), grades(), null)).toBeNull();
    expect(gradeAt(all, "asset", "OUTR3")).toBeNull();
  });

  it("sem a própria, cada escopo herda da pessoa ou da calculada dele; o setor não tem uma só", () => {
    const { calculated } = fort();
    // A de FORT3 subiu um degrau pelo histórico: a do segmento continua Intermediário.
    expect(inheritedGrade(fortScopes(), "asset", grades(), calculated)).toEqual({ scope: "calculated", grade: "perennial" });
    expect(inheritedGrade(fortScopes(), "segment", grades(), calculated)).toEqual({ scope: "calculated", grade: "intermediate" });
    expect(inheritedGrade(fortScopes(), "sector", grades(), calculated)).toBeNull();
    const all = grades(sector("perennial"), segment("intermediate"));
    expect(inheritedGrade(fortScopes(), "asset", all, calculated)?.scope).toBe("segment");
    expect(inheritedGrade(fortScopes(), "segment", all, calculated)?.scope).toBe("sector");
  });

  it("por que não há calculada: o fundo, quem a B3 não classifica e a leitura que ainda não chegou", () => {
    expect(noGradeReason("company", fort())).toBeNull();
    expect(noGradeReason("fund", criterionOf("FAKE11", "segment"))).toBe("fund");
    expect(noGradeReason("company", criterionOf("SOLO3", "segment"))).toBe("unclassified");
    setSealScenario("stability-not-read");
    expect(noGradeReason("company", fort())).toBe("waiting");
    expect(noGradeReason("company", criterionOf("SOLO3", "segment"))).toBe("unclassified");
  });
});

describe("a nota e a origem dela, em palavras", () => {
  const calculated = { scope: "calculated", grade: "perennial" } as const;

  it("de quem é a que vale", () => {
    expect(gradeOriginText(calculated)).toBe("Calculada pelo Prumo");
    expect(gradeOriginText(sector("perennial"))).toBe("Sua nota, pelo setor Bens Industriais");
    expect(gradeOriginText(segment("perennial"))).toBe("Sua nota, pelo segmento Motores, Compressores e Outros");
    expect(gradeOriginText(only("perennial"))).toBe("Sua nota, só para FORT3");
    expect(gradeOriginText({ scope: "fund_segment", key: "none", grade: "perennial" })).toBe("Sua nota, para os FIIs sem segmento declarado");
    expect(gradeOriginText({ scope: "fund_segment", key: "Logística", grade: "perennial" })).toBe("Sua nota, pelo segmento Logística");
  });

  it("a origem na linha de uma tabela não repete o escopo da própria linha", () => {
    expect(gradeWithOrigin(calculated, "asset")).toBe("Estável, calculada");
    expect(gradeWithOrigin(only("unstable"), "asset")).toBe("Instável, sua");
    expect(gradeWithOrigin(sector("unstable"), "asset")).toBe("Instável, sua, pelo setor");
    expect(gradeWithOrigin(segment("unstable"), "segment")).toBe("Instável, sua");
  });

  it("com a da pessoa valendo, a calculada continua dita, diferente ou igual", () => {
    expect(besideCalculatedText(only("unstable"), fort().calculated)).toBe("A calculada é Estável.");
    expect(besideCalculatedText(only("perennial"), fort().calculated)).toBe("A calculada também é Estável.");
    expect(besideCalculatedText(calculated, fort().calculated)).toBe("");
    expect(besideCalculatedText(only("perennial"), null)).toBe("");
  });

  it("a pílula tracejada diz de onde vem", () => {
    expect(inheritedText(calculated, { scope: "asset", key: "FORT3" })).toBe("Calculada para FORT3: Estável");
    expect(inheritedText(calculated, { scope: "segment", key: MOTORS })).toBe("Calculada para o segmento: Estável");
    expect(inheritedText(sector("perennial"), { scope: "asset", key: "FORT3" })).toBe("Igual ao setor: Estável");
  });

  it("voltar diz para onde a nota volta: nunca promete a calculada com outra nota no caminho", () => {
    expect(backText(calculated, "asset", true)).toBe("Voltar à calculada (Estável)");
    expect(backText(segment("intermediate"), "asset", true)).toBe("Voltar à do segmento (Intermediário)");
    expect(backText(sector("unstable"), "asset", true)).toBe("Voltar à do setor (Instável)");
    expect(backText(null, "sector", true)).toBe("Voltar às calculadas");
    expect(backText({ scope: "calculated", grade: "intermediate" }, "segment", true)).toBe("Voltar às calculadas");
    expect(backText(null, "fund_segment", false)).toBe("Tirar a nota");
    expect(backText(null, "asset", false)).toBe("Tirar a nota");
  });

  it("o que valia antes e o que continua valendo na falha", () => {
    expect(beforeText(calculated, "asset", true)).toBe("calculada");
    expect(beforeText(calculated, "segment", true)).toBe("calculadas");
    expect(beforeText(null, "sector", true)).toBe("calculadas");
    expect(beforeText(sector("perennial"), "asset", true)).toBe("Estável, a do setor");
    expect(beforeText(null, "fund_segment", false)).toBe("sem nota");
    expect(stillText(calculated)).toBe("Continua valendo a calculada (Estável).");
    expect(stillText(only("unstable"))).toBe("Continua valendo a sua nota, Instável.");
    expect(stillText(null)).toBe("");
    expect(keptText("unstable", calculated, true)).toBe("Continua valendo a sua nota, Instável.");
    expect(keptText(null, calculated, true)).toBe("Continua valendo a calculada (Estável).");
    expect(keptText(null, null, true)).toBe("Continuam valendo as calculadas.");
    expect(keptText(null, null, false)).toBe("");
  });

  it("uma nota mais específica vence: diz qual", () => {
    expect(winnerText({ scope: "asset", key: "DELT3", grade: "unstable" })).toBe("Vale agora: Instável, a nota só de DELT3.");
    expect(winnerText({ scope: "segment", key: BANKS, grade: "perennial" })).toBe("Vale agora: Estável, a nota do segmento Bancos.");
  });

  it("quantos papéis a nota alcança e o que ela põe de lado, antes do toque", () => {
    const settings = fakeSealSettings();
    expect(scopeReach(settings, { scope: "sector", key: "Bens Industriais" }, true)).toBe(
      "Bens Industriais: vale para 41 ações do setor, no lugar das calculadas. O histórico de cada empresa deixa de contar.",
    );
    expect(scopeReach(settings, { scope: "segment", key: BANKS }, true)).toBe("Bancos: vale para 20 ações do segmento, no lugar das calculadas. O histórico de cada empresa deixa de contar.");
    expect(scopeReach(settings, { scope: "segment", key: BANKS }, false)).toBe("Bancos: vale para 20 ações do segmento.");
    expect(scopeReach(settings, { scope: "asset", key: "FORT3" }, true)).toBe("Vale só para FORT3, no lugar da calculada.");
    expect(scopeReach(settings, { scope: "asset", key: "SOLO3" }, false)).toBe("Vale só para SOLO3.");
    expect(scopeReach(settings, { scope: "fund_segment", key: "Logística" }, false)).toBe("Logística: vale para 32 FIIs do segmento.");
    expect(scopeReach(settings, { scope: "fund_segment", key: "none" }, false)).toBe("Sem segmento declarado: vale para os 39 FIIs nesse caso.");
    // Um lugar que saiu do catálogo não inventa contagem.
    expect(scopeReach(settings, { scope: "sector", key: "Extinto" }, false)).toBe("Extinto: vale para as ações do setor.");
    expect(scopeReach(settings, { scope: "fund_segment", key: "Extinto" }, false)).toBe("Extinto: vale para os FIIs do segmento.");
    const tiny = { ...settings, catalog: { ...settings.catalog, sectors: [{ name: "Outros", count: 1, segments: [] }], fund_segments: [{ key: "none", name: null, count: 1 }] } };
    expect(scopeReach(tiny, { scope: "sector", key: "Outros" }, true)).toBe("Outros: vale para 1 ação do setor, no lugar da calculada.");
    expect(scopeReach(tiny, { scope: "fund_segment", key: "none" }, false)).toContain("vale para o FII nesse caso.");
    expect(scopeReach({ ...tiny, catalog: { ...tiny.catalog, fund_segments: [] } }, { scope: "fund_segment", key: "none" }, false)).toContain("vale para os FIIs nesse caso.");
  });
});

describe("quanto falta: só o que a pessoa pode dar", () => {
  const mine = ["FORT3", "ALFA4", "GAMA11", "SOLO3", "FAKE11", "HGLG11", "TIJO11", "PAPL11", "FICB11"];

  it("uma nota por segmento de FII e uma por ação que a B3 não classifica; ação com calculada não é tarefa", () => {
    const seals = sealsOf(...mine);
    expect(ownAssets(seals).map((a) => a.symbol)).toEqual(["ALFA4", "FAKE11", "FORT3", "GAMA11", "HGLG11", "SOLO3", "TIJO11"]);
    const task = taskFromSeals(seals);
    expect(task).toEqual({
      assets: 7,
      owners: { calculated: 3, person: 0, waiting: 0, missing: 4 },
      fundSegments: ["Logística", "Lajes Corporativas"],
      unclassified: ["SOLO3"],
    });
    expect(taskFromGrades(ownAssets(seals), grades())).toEqual(task);
    expect(gradesLeft(task)).toBe(3);
    expect(taskTitle(task)).toBe("Faltam 3 notas de estabilidade, para 4 dos seus 7 ativos");
    expect(taskSubtitle(task)).toBe("As das ações já vêm calculadas; as dos FIIs são suas.");
    expect(noticeText(task)).toBe("Selo Prumo: faltam 3 notas de estabilidade na sua carteira, em 2 segmentos de FII e 1 ação sem classificação na B3.");
    expect(taskHref(task)).toBe(SEAL_GRADES_HREF);
    expect(taskHref(taskFromSeals(sealsOf("FAKE11")))).toBe(SEAL_FUNDS_HREF);
    expect(taskHref(taskFromSeals(sealsOf("SOLO3")))).toBe(SEAL_ASSETS_HREF);
  });

  it("carteira só de ações classificadas nunca tem o que dar", () => {
    const task = taskFromSeals(sealsOf("FORT3", "ALFA4", "BETA3"));
    expect(gradesLeft(task)).toBe(0);
    expect(taskTitle(task)).toBe("Os seus 3 ativos têm nota de estabilidade");
    expect(taskSubtitle(task)).toBe("3 calculadas pelo Prumo.");
  });

  it("a conta que ainda não chegou não é tarefa da pessoa", () => {
    setSealScenario("stability-not-read");
    const seals = sealsOf("FORT3", "ALFA4");
    for (const task of [taskFromSeals(seals), taskFromGrades(ownAssets(seals), grades())]) {
      expect(task.owners).toEqual({ calculated: 0, person: 0, waiting: 2, missing: 0 });
      expect(gradesLeft(task)).toBe(0);
      expect(taskTitle(task)).toBe("A nota de estabilidade das ações ainda está em cálculo");
      expect(taskSubtitle(task)).toMatch(/^O Prumo está lendo os balanços de todos os anos desde 2010\./);
      expect(taskSummary(task)).toBe("Dos seus 2 ativos, 2 ainda estão em cálculo.");
    }
  });

  it("falta uma nota só: o aviso diz qual, sem prometer o selo completo", () => {
    const nothing = { assets: 7, owners: { calculated: 6, person: 0, waiting: 0, missing: 1 }, fundSegments: [], unclassified: [] };
    const lead = "Selo Prumo: falta 1 nota de estabilidade na sua carteira,";
    expect(noticeText({ ...nothing, fundSegments: ["Logística"] })).toBe(`${lead} a de Logística, nos FIIs.`);
    expect(noticeText({ ...nothing, fundSegments: ["none"] })).toBe(`${lead} a dos FIIs sem segmento declarado.`);
    expect(noticeText({ ...nothing, unclassified: ["SOLO3"] })).toBe(`${lead} a de SOLO3, que a B3 não classifica.`);
  });

  it("pelas notas da tela, o título e a barra respondem no toque", () => {
    const own = ownAssets(sealsOf("ALFA4", "FORT3", "FAKE11"));
    const before = taskFromGrades(own, grades());
    expect(taskTitle(before)).toBe("Falta 1 nota de estabilidade, para 1 dos seus 3 ativos");
    expect(taskParts(before).map(({ label }) => label)).toEqual(["2 calculadas", "1 sem nota"]);
    expect(taskSummary(before)).toBe("Dos seus 3 ativos, 2 têm a nota calculada e 1 está sem nota.");
    const done = taskFromGrades(own, grades({ scope: "fund_segment", key: "Logística", grade: "perennial" }));
    expect(taskTitle(done)).toBe("Os seus 3 ativos têm nota de estabilidade");
    expect(taskSubtitle(done)).toBe("2 calculadas pelo Prumo e 1 sua.");
    const all = taskFromGrades(own, grades({ scope: "fund_segment", key: "Logística", grade: "perennial" }, sector("unstable"), only("unstable", "ALFA4")));
    expect(taskSubtitle(all)).toBe("3 suas.");
    expect(taskParts(all).map(({ label }) => label)).toEqual(["3 suas"]);
  });

  it("o título diz as notas e os ativos: uma nota de segmento vale para vários, e a barra conta os ativos", () => {
    const left = (missing: number, assets: number, fundSegments: string[]) =>
      taskTitle({ assets, owners: { calculated: assets - missing, person: 0, waiting: 0, missing }, fundSegments, unclassified: [] });
    expect(left(8, 18, ["Logística", "Lajes Corporativas", "Shoppings", "Híbrido", "none"])).toBe("Faltam 5 notas de estabilidade, para 8 dos seus 18 ativos");
    expect(left(1, 18, ["Logística"])).toBe("Falta 1 nota de estabilidade, para 1 dos seus 18 ativos");
    expect(left(3, 18, ["Logística"])).toBe("Falta 1 nota de estabilidade, para 3 dos seus 18 ativos");
    // Todos sem nota: "3 dos seus 3" não diria nada a mais.
    expect(left(3, 3, ["Logística", "none"])).toBe("Faltam 2 notas de estabilidade para os seus 3 ativos");
  });

  it("um ativo só e nenhum", () => {
    const one = taskFromGrades(ownAssets(sealsOf("FAKE11")), grades());
    expect(taskTitle(one)).toBe("Falta 1 nota de estabilidade para o seu ativo");
    expect(taskSummary(one)).toBe("O seu ativo está sem nota.");
    expect(taskTitle(taskFromGrades(ownAssets(sealsOf("FORT3")), grades()))).toBe("O seu ativo tem nota de estabilidade");
    const none = taskFromGrades([], grades());
    expect(taskTitle(none)).toBe("A nota de estabilidade das ações já vem calculada");
    expect(taskSubtitle(none)).toBe("Troque a que você não aceitar. Nos FIIs, a nota é sua.");
  });

  it("as linhas que faltam são as do título, menos as ações sem classificação", () => {
    const own = ownAssets(sealsOf("FORT3", "HGLG11", "FAKE11", "TRXF11", "SOLO3"));
    const start = taskFromGrades(own, grades());
    expect(missingRows(start)).toEqual(new Set(["fund_segment:Logística", "fund_segment:none"]));
    expect(missingRows(start).size).toBe(gradesLeft(start) - start.unclassified.length);
    // Um dos dois FIIs do segmento com nota só dele: o outro continua sem nenhuma, e a linha também.
    expect(missingRows(taskFromGrades(own, grades(only("unstable", "FAKE11")))).has("fund_segment:Logística")).toBe(true);
    expect(missingRows(taskFromGrades(own, grades(only("unstable", "FAKE11"), only("unstable", "HGLG11")))).has("fund_segment:Logística")).toBe(false);
  });

  it("o título da tabela conta as notas que valem", () => {
    const own = ownAssets(sealsOf("FORT3", "ALFA4", "BETA3", "NOVA3", "FAKE11"));
    expect(ownTitle(own, grades())).toBe("Os seus 5 ativos: 2 Estável, 2 Instável e 1 sem nota");
    expect(ownTitle(own.slice(0, 1), grades())).toBe("O seu ativo: 1 Estável");
    expect(ownTitle([], grades())).toBe("Os seus ativos");
  });

  it("a cobertura da B3 inteira", () => {
    expect(coverageText(fakeSealSettings())).toBe("Na B3 inteira: 337 de 339 ações têm a calculada e nenhuma tem a sua. Dos 209 FIIs, nenhum tem a sua.");
    setSealGrade("sector", "Outros", "unstable");
    gradeEveryFundSegment();
    expect(coverageText(fakeSealSettings())).toBe("Na B3 inteira: 337 de 339 ações têm a calculada e 12 têm a sua. Dos 209 FIIs, 209 têm a sua.");
  });
});

describe("a linha do filtro do Rastreador", () => {
  const { coverage } = fakeSealSettings();
  const base = "Quantos papéis em todas as ações, antes dos outros filtros.";

  it("ações: a calculada, a que ainda falta à B3 e a leitura que não chegou", () => {
    expect(countsHint("stocks", coverage)).toEqual({
      text: `${base} A nota de estabilidade é calculada; a sua, quando há, vale no lugar. 2 não têm segmento na B3 e dependem da sua nota.`,
      link: { text: "Ver as notas", href: SEAL_COMPARE_HREF },
    });
    expect(countsHint("stocks", { ...coverage, companies_calculated: coverage.companies }).text).toMatch(/vale no lugar\.$/);
    expect(countsHint("stocks", { ...coverage, companies_calculated: coverage.companies - 1 }).text).toMatch(/1 não tem segmento na B3 e depende da sua nota\.$/);
    expect(countsHint("stocks", { ...coverage, companies_calculated: 0 })).toEqual({
      text: "A nota de estabilidade das ações ainda está em cálculo: sem ela, o selo só chega a Incompleto ou a Não atende.",
      link: null,
    });
  });

  it("FIIs: a nota é da pessoa, com o caminho para dar as que faltam", () => {
    const link = { text: "Dar as notas", href: SEAL_FUNDS_HREF };
    expect(countsHint("funds", coverage)).toEqual({ text: "Sem a sua nota de estabilidade, o selo do FII só chega a Incompleto ou a Não atende.", link });
    expect(countsHint("funds", { ...coverage, funds_graded: 208 })).toEqual({
      text: "Quantos papéis em todos os FIIs, antes dos outros filtros. Dos 209 que podem ter selo, 1 está sem a sua nota de estabilidade e só chega a Incompleto ou a Não atende.",
      link,
    });
    expect(countsHint("funds", { ...coverage, funds_graded: 209 })).toEqual({ text: "Quantos papéis em todos os FIIs, antes dos outros filtros.", link: null });
  });

  it("enquanto as notas não chegam, só o que se conta", () => {
    expect(countsHint("stocks", undefined)).toEqual({ text: base, link: null });
  });
});

describe("as linhas de setor e de segmento", () => {
  const { catalog } = fakeSealSettings();
  const own = ownAssets(sealsOf("FORT3", "ALFA4", "GAMA11", "FAKE11", "HGLG11", "BTLG11", "TRXF11"));
  const rowOf = (name: string, assets: readonly OwnAsset[] = own) => {
    const row = sectorRows(catalog.sectors, assets).find((r) => r.name === name);
    if (!row) throw new Error(`sem o setor ${name}`);
    return row;
  };

  it("os setores da pessoa primeiro, com os códigos na linha", () => {
    const { mine, others } = splitRows(sectorRows(catalog.sectors, own));
    expect(mine.map((r) => r.name)).toEqual(["Bens Industriais", "Utilidade Pública"]);
    expect(rowDetail(rowOf("Utilidade Pública"), grades())).toBe("60 ações · seus: ALFA4, GAMA11");
    expect(rowDetail(rowOf("Bens Industriais"), grades())).toBe("41 ações · seu: FORT3");
    expect(others.length).toBe(catalog.sectors.length - 2);
    expect(rowDetail(rowOf("Financeiro"), grades())).toBe("63 ações");
    const [banks] = rowOf("Financeiro").segments;
    expect(banks && rowDetail(banks, grades())).toBe("Intermediários Financeiros · 20 ações, como DELT3 e BANF4");
    expect(banks?.calculated?.grade).toBe("perennial");
  });

  it("os FIIs: o que não declara é o último, com a explicação", () => {
    const last = fundRows(catalog.fund_segments, own).at(-1);
    expect(last?.key).toBe("none");
    expect(last && rowDetail(last, grades())).toMatch(/FIIs em que o administrador não diz o segmento\. A nota vale para todos eles\. Seu: TRXF11\.$/);
    const unowned = fundRows(catalog.fund_segments, []).at(-1);
    expect(unowned && rowDetail(unowned, grades())).toMatch(/A nota vale para todos eles\.$/);
  });

  it("mais de quatro ativos na linha viram “e mais N”, e quem tem nota só dele sai marcado", () => {
    const row = rowOf("Financeiro", []);
    expect(rowDetail({ ...row, own: ["A3", "B3", "C3", "D3", "E3", "F3"] }, grades())).toContain("seus: A3, B3, C3, D3 e mais 2");
    expect(rowDetail(rowOf("Utilidade Pública"), grades(only("unstable", "ALFA4")))).toBe("60 ações · seus: ALFA4 (nota própria), GAMA11");
  });

  it("o que vale num setor: as calculadas de dentro, ou a da pessoa e quem fica de fora dela", () => {
    const financial = rowOf("Financeiro");
    const bankOnly: SealGradeEntry = { scope: "segment", key: BANKS, grade: "unstable" };
    const whole: SealGradeEntry = { scope: "sector", key: "Financeiro", grade: "perennial" };
    const alone = ownAssets(sealsOf("DELT3", "HOLD4", "FORT3"));
    expect(sectorCoverText(financial, grades(), alone)).toBe("Calculadas: 2 Estável · 3 Intermediário · 1 Instável");
    expect(sectorCoverText(financial, grades(bankOnly), alone)).toBe("Calculadas: 1 Estável · 3 Intermediário · 1 Instável · 1 com a sua nota");
    expect(sectorCoverText(financial, grades(whole), alone)).toBe("Sua nota. Vale para 6 segmentos, no lugar das calculadas.");
    expect(sectorCoverText(financial, grades(whole, bankOnly), alone)).toBe("Sua nota. Vale para 5 segmentos, no lugar das calculadas. 1 segmento tem nota sua e fica com ela.");
    expect(sectorCoverText(financial, grades(whole, only("unstable", "HOLD4")), alone)).toBe("Sua nota. Vale para 6 segmentos, no lugar das calculadas. 1 ativo tem nota sua e fica com ela.");
    expect(sectorCoverText(financial, grades(whole, bankOnly, only("unstable", "HOLD4")), alone)).toBe(
      "Sua nota. Vale para 5 segmentos, no lugar das calculadas. 1 segmento e 1 ativo têm nota sua e ficam com ela.",
    );
    // FORT3 é de outro setor: não entra na conta deste.
    expect(sectorCoverText(financial, grades(whole, only("unstable")), alone)).toBe("Sua nota. Vale para 6 segmentos, no lugar das calculadas.");
  });

  it("o setor de um segmento só e o que ainda não foi lido", () => {
    const oil = rowOf("Outros", []);
    expect(sectorCoverText(oil, grades({ scope: "sector", key: "Outros", grade: "perennial" }), [])).toBe("Sua nota. Vale para 1 segmento, no lugar da calculada.");
    const inner: SealGradeEntry = { scope: "segment", key: "Outros|Outros|Outros", grade: "unstable" };
    expect(sectorCoverText(oil, grades({ scope: "sector", key: "Outros", grade: "perennial" }, inner), [])).toBe(
      "Sua nota. Não vale para nenhum segmento agora. 1 segmento tem nota sua e fica com ela.",
    );
    expect(sectorCoverText(oil, grades(inner), [])).toBe("1 com a sua nota");
    setSealScenario("stability-not-read");
    const [waiting] = sectorRows(fakeSealSettings().catalog.sectors, []);
    expect(waiting && sectorCoverText(waiting, grades(), [])).toBe("");
    expect(waiting && sectorCoverText(waiting, grades(sector("perennial")), [])).toBe("Sua nota. Vale para 6 segmentos.");
  });

  it("as calculadas do setor, na seção do ativo", () => {
    expect(sectorCountsText(fakeSealSettings(), "Financeiro")).toBe("Calculadas neste setor: 2 Estável · 3 Intermediário · 1 Instável");
    expect(sectorCountsText(fakeSealSettings(), "Extinto")).toBe("");
  });
});

describe("as notas da pessoa em ações", () => {
  const seals = () => sealsOf("FORT3", "ALFA4", "SOLO3", "FAKE11");
  const all: SealGradeEntry[] = [
    sector("perennial"),
    { scope: "segment", key: POWER, grade: "unstable" },
    only("unstable"),
    only("unstable", "SOLO3"),
    only("unstable", "FAKE11"),
    { scope: "fund_segment", key: "Logística", grade: "perennial" },
  ];

  it("voltar todas não leva as dos FIIs nem as de quem a B3 não classifica", () => {
    expect(stockGrades(all, seals()).map(({ key }) => key)).toEqual(["Bens Industriais", POWER, "FORT3"]);
    expect(stockGrades([only("unstable", "FAKE11")], seals())).toEqual([]);
  });

  it("a frase diz quantas de cada", () => {
    expect(stockGradesText(stockGrades(all, seals()))).toBe("Você tem 3 notas em ações: 1 de setor, 1 de segmento e 1 de ativo.");
    expect(stockGradesText([sector("perennial")])).toBe("Você tem 1 nota em ações, de setor.");
    expect(stockGradesText([sector("perennial"), { ...sector("perennial"), key: "Outros" }])).toBe("Você tem 2 notas em ações, todas de setor.");
  });
});

describe("a mudança e a volta", () => {
  it("o Desfazer devolve a nota de antes, ou tira a que não havia", () => {
    const index = grades(sector("perennial"));
    expect(gradeStep(index, "sector", "Bens Industriais", "unstable")).toEqual({
      patch: { scope: "sector", key: "Bens Industriais", grade: "unstable" },
      undo: { scope: "sector", key: "Bens Industriais", grade: "perennial" },
      before: "Estável",
    });
    const first = gradeStep(index, "asset", "FORT3", "unstable", "calculada");
    expect(first.undo.grade).toBeNull();
    expect(first.before).toBe("calculada");
    expect(gradeStep(index, "asset", "FAKE11", "unstable").before).toBe("sem nota");
  });
});
