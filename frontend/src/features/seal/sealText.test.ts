import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { SEAL_GRADES, SEAL_LEVELS, SEAL_NONE_REASONS, SEAL_NOTES, SEAL_REASONS, SEAL_SOURCES, SEAL_STATES, type SealFact } from "../../api/sealTypes";
import { createMoney } from "../../lib/money";
import { ALL_CRITERIA, bare, criterionOf } from "../../test/sealSamples";
import { ADVICE } from "../../test/riskPages";
import { setSealScenario } from "../../test/sealFake";
import * as text from "./sealText";

// `import.meta.url` com o caminho numa variável: escrito direto, o Vite o trocaria pelo endereço do arquivo.
const DOC = "../../../../docs/selo.md";
const doc = readFileSync(new URL(DOC, import.meta.url), "utf8");
const money = createMoney(false);
const closed = createMoney(true);
const fact = (label: string, value: string | null, unit = "percent"): SealFact => ({ label, value, unit, key: false });

/**
 * O que a neutralidade permite: o estado "atenção", as duas negações do Prumo, "o
 * que o fundo ainda deve", que é a dívida dele (não um conselho), e a pergunta
 * sobre os clientes da empresa (quem compra ali são eles).
 */
const ALLOWED = /atenção|não sugere|não é recomendação|o que o fundo ainda deve|clientes continuam comprando/gi;

/** Os textos de `value`, por dentro de listas e objetos (funções são chamadas à parte). */
function strings(value: unknown): string[] {
  if (typeof value === "string") return [value];
  if (Array.isArray(value)) return value.flatMap(strings);
  return value !== null && typeof value === "object" ? Object.values(value).flatMap(strings) : [];
}

describe("todo código do contrato tem texto próprio, e o desconhecido tem reserva", () => {
  it("níveis e estados", () => {
    for (const level of SEAL_LEVELS) expect(text.levelText(level, null)).not.toBe("");
    expect(new Set(SEAL_LEVELS.map((level) => text.LEVEL_TEXT[level])).size).toBe(SEAL_LEVELS.length);
    for (const state of SEAL_STATES) expect(text.stateText(bare("debt", state))).toBe(text.STATE_TEXT[state]);
    // Só o que a pessoa pode responder falta "a ela"; o que o Prumo ainda não leu é falta de dado.
    expect(text.stateText(bare("segment", "missing", { reason: "segment_not_graded" }))).toBe("Falta a sua nota");
    expect(text.stateText(bare("segment", "missing", { reason: "stability_not_read" }))).toBe("Sem dado");
    expect(text.levelText("none", "pending")).toBe("Selo em cálculo");
    expect(text.levelText("none", "etf")).toBe("Sem selo");
    expect(text.levelListText("none", "pending").text).toBe("Selo em cálculo");
    expect(text.levelListText("caveat", null)).toEqual({ lead: "Atende ", text: "Com ressalva" });
    expect(text.ruledLevels).toEqual(["all_met", "caveat", "attention", "not_met", "incomplete"]);
  });

  it("por que não há selo", () => {
    const reserve = text.noneText("codigo_novo");
    expect(reserve.sentence).toBe("Este ativo não tem selo.");
    expect(text.noneText(null)).toEqual(reserve);
    for (const reason of SEAL_NONE_REASONS) {
      expect(text.noneText(reason).sentence, reason).not.toBe(reserve.sentence);
      expect(text.noneText(reason).short, reason).not.toBe(reserve.short);
    }
  });

  it("motivos, por extenso e curtos", () => {
    const reserve = text.reasonText(bare("debt", "missing", { reason: "codigo_novo" }), money);
    expect(reserve).toBe("O Prumo não tem este número agora.");
    expect(text.reasonText(bare("debt", "missing"), money)).toBe(reserve);
    for (const reason of SEAL_REASONS) {
      expect(text.reasonText(bare("debt", "missing", { reason }), money), reason).not.toBe(reserve);
      // O segmento sem nota não usa o motivo curto: o estado já é "Falta a sua nota".
      if (reason !== "segment_not_graded") expect(text.REASON_SHORT[reason], reason).toBeTruthy();
    }
  });

  it("observações e fontes: a desconhecida não inventa frase", () => {
    for (const note of SEAL_NOTES) expect(text.noteText(bare("profit", "caution", { note }), money), note).not.toBe("");
    expect(text.noteText(bare("profit", "met", { note: "codigo_novo" }), money)).toBe("");
    expect(text.noteText(bare("profit", "met"), money)).toBe("");
    for (const source of SEAL_SOURCES) expect(text.SEAL_SOURCE_TEXT[source], source).toBeTruthy();
    const period = { from: "2021", to: "2025" };
    expect(text.sourceLine(bare("debt", "met", { source: "cvm_annual", period }))).toBe("2021–2025 · balanços anuais da CVM");
    expect(text.sourceLine(bare("profit", "met", { source: "cvm_annual", period }))).toBe("2021–2025 · balanços anuais da CVM; tempo em bolsa, CVM e B3");
    expect(text.sourceLine(bare("debt", "met", { source: "fonte_nova", period }))).toBe("2021–2025");
    expect(text.sourceLine(bare("debt", "met"))).toBe("");
  });

  it("critérios, notas de segmento e o ⓘ de cada um", () => {
    for (const criterion of ALL_CRITERIA) {
      expect(text.CRITERION_NAME[criterion]).toBeTruthy();
      expect(text.CRITERION_IN_TEXT[criterion]).toBeTruthy();
      expect(text.CRITERION_INFO[criterion].text).toBeTruthy();
    }
    expect(text.gradeWord("perennial")).toBe("Estável");
    expect(text.gradeWord(null)).toBe("sem nota");
  });
});

describe("a nota de estabilidade: os textos aprovados, letra por letra (docs/selo.md)", () => {
  it("o nome, as respostas e o significado de cada nota, com o Intermediário sempre no meio", () => {
    expect(SEAL_GRADES.map((grade) => [text.GRADE_TEXT[grade], text.GRADE_ANSWERS[grade], text.GRADE_MEANING[grade]])).toEqual([
      ["Estável", "sim nas três", "o negócio dá resultado em qualquer fase da economia"],
      ["Intermediário", "sim em uma ou duas", "o resultado varia com a economia"],
      ["Instável", "não nas três", "o resultado muda muito de uma fase da economia para outra"],
    ]);
    expect(text.GRADE_KEY).toBe("Sim nas três: Estável. Sim em uma ou duas: Intermediário. Não nas três: Instável.");
    // "Estável" e "Instável" diferem por três letras: em nenhuma frase ficam vizinhas.
    for (const sentence of [text.GRADE_KEY, text.limitLine(criterionOf("FORT3", "segment"))]) {
      expect(sentence.toLowerCase().match(/estável|intermediário|instável/g)).toEqual(["estável", "intermediário", "instável"]);
    }
  });

  it("as três perguntas, os títulos e a linha de opinião", () => {
    expect(text.GRADE_QUESTIONS_TITLE).toBe("Para pensar na sua nota");
    expect(text.GRADE_QUESTIONS).toEqual([
      "Na crise, os clientes continuam comprando ou alugando?",
      "A receita vem de contrato longo ou de conta de todo mês?",
      "Juros, dólar e matéria-prima pesam pouco no resultado?",
    ]);
    expect(text.GRADE_ANSWERS_TITLE).toBe("O que cada nota quer dizer");
    expect(text.GRADE_OPINION).toBe("As perguntas só ajudam a pensar: o Prumo não guarda as respostas nem muda a nota por elas.");
  });

  it("o ⓘ do critério: no FII, a nota é só da pessoa", () => {
    expect(text.criterionInfo("segment", "company").text).toMatch(/^O Prumo calcula a nota com os balanços desde 2010/);
    expect(text.criterionInfo("segment", "fund").text).toMatch(/^No FII, a nota é sua/);
    expect(text.criterionInfo("debt", "fund")).toBe(text.CRITERION_INFO.debt);
  });

  it("os números do acerto na tela são os do contrato", () => {
    const { companies, operation, net } = text.GRADE_CHECK;
    // A prosa do contrato quebra linha onde quer: conta o número de empresas e os seis percentuais, nessa ordem, no mesmo parágrafo.
    const paragraph = doc.split(/\n\s*\n/).find((p) => p.includes(`${companies} companhias`)) ?? "";
    const shares = SEAL_GRADES.map((grade) => operation[grade]).concat(SEAL_GRADES.map((grade) => net[grade]));
    const written = [...paragraph.slice(paragraph.indexOf(`${companies} companhias`)).matchAll(/(\d+)%/g)].map((m) => Number(m[1]));
    expect(written.slice(0, 6)).toEqual(shares);
  });
});

describe("os números", () => {
  it("percentual do selo já vem em percentual: 5 sai 5,0%, não 500%", () => {
    expect(text.valueText(criterionOf("FAKE11", "vacancy"))).toBe("5,0%");
    expect(text.valueText(criterionOf("FORT3", "tag_along"))).toBe("100%");
  });

  it("o número à vista nunca contradiz o estado por arredondamento", () => {
    expect(text.valueText(criterionOf("ALFA4", "debt", { value: 2.004 }))).toBe("2,004×");
    expect(text.valueText(criterionOf("ALFA4", "debt", { value: 2 }))).toBe("2,00×");
    expect(text.valueText(criterionOf("FAKE11", "vacancy", { value: 10.04 }))).toBe("10,04%");
    expect(text.valueText(criterionOf("FAKE11", "leverage", { value: 15.0001 }))).toBe("15,0001%");
    // Sem limite, a casa de sempre; sem número, nada (o motivo entra no lugar).
    expect(text.valueText(criterionOf("FAKE11", "vacancy", { value: 10.04, limits: null }))).toBe("10,0%");
    expect(text.valueText(bare("debt", "missing"))).toBeNull();
  });

  it("limite por extenso, na unidade dele e com o número da pessoa", () => {
    expect(text.limitText(2.5, "multiple")).toBe("2,5×");
    expect(text.limitText(15, "percent")).toBe("15%");
    expect(text.limitText(10, null)).toBe("10");
    expect(text.limitLine(criterionOf("FORT3", "debt"))).toBe("Atende até 2×; atenção até 3×");
    // "com 10" podia ser lido como exatamente 10: a mesma palavra dos Ajustes.
    expect(text.limitLine(criterionOf("FAKE11", "properties"))).toBe("Atende a partir de 10; atenção a partir de 5");
    expect(text.limitLine(criterionOf("FORT3", "tag_along"))).toBe("Atende a partir de 100%; atenção a partir de 80%");
    // 10 de 10 é o máximo; com um limite menor, também é "a partir de".
    const profit = criterionOf("FORT3", "profit");
    expect(text.limitLine(profit)).toBe("Atende com 10 de 10 e 10 anos em bolsa");
    expect(text.limitLine({ ...profit, limits: { met: 8, caution: 6, listed_met: 1, listed_caution: 0 } })).toBe("Atende a partir de 8 de 10 e 1 ano em bolsa");
    expect(text.limitLine(criterionOf("FORT3", "segment"))).toBe("Estável atende; intermediário, atenção; instável, não atende");
    expect(text.limitLine(bare("debt", "missing"))).toBe("");
  });

  it("tempo em bolsa e fatos", () => {
    expect(text.listedText(28.4)).toBe("28 anos em bolsa");
    expect(text.listedText(1)).toBe("1 ano em bolsa");
    expect(text.listedText(0.6)).toBe("menos de 1 ano em bolsa");
    expect(text.listedText(null)).toBe("");
    const odd = bare("debt", "met", { facts: [fact("a", null), fact("b", "x"), fact("c", "1.5")] });
    expect(["a", "b", "c", "d"].map((label) => text.factNumber(odd, label))).toEqual([null, null, 1.5, null]);
  });
});

describe("as frases que dependem dos fatos", () => {
  it("dados parados dizem o último exercício, quando há", () => {
    const stale = { reason: "stale_data" } as const;
    expect(text.reasonText(bare("profit", "missing", { ...stale, period: { from: "2015", to: "2019-12-31" } }), money)).toBe(
      "A empresa parou de entregar balanço à CVM. O último é de 2019.",
    );
    expect(text.reasonText(bare("profit", "missing", { ...stale, facts: [fact("2018", "1", "brl")] }), money)).toContain("O último é de 2018.");
    expect(text.reasonText(bare("profit", "missing", stale), money)).toBe("A empresa parou de entregar balanço à CVM.");
  });

  it("a dívida que pode estar em outra linha mostra as duas alavancagens; o R$ some com o olho fechado", () => {
    const hybrid = criterionOf("HIBR11", "leverage");
    expect(hybrid.reason).toBe("debt_may_be_elsewhere");
    expect(text.reasonText(hybrid, money)).toMatch(/R\$\s40/);
    expect(text.reasonText(hybrid, money)).toContain("Sem eles, a alavancagem é 12,0%; com eles, 19,0%, e o estado muda.");
    expect(text.reasonText(hybrid, closed)).toContain("R$ •••• em “outros valores a pagar”");
    expect(text.reasonText(hybrid, closed)).toContain("12,0%");
    expect(text.reasonText({ ...hybrid, facts: [] }, money)).toBe("O fundo tem “outros valores a pagar” que podem ser dívida, e eles mudam o estado.");
  });

  it("sem imóvel no informe: a frase muda com o critério", () => {
    expect(text.reasonText(bare("vacancy", "missing", { reason: "no_properties" }), money)).toContain("não há vacância a medir");
    expect(text.reasonText(bare("properties", "missing", { reason: "no_properties" }), money)).toContain("dentro de empresas");
  });

  it("observações com número: o ano sem EBITDA, o tempo em bolsa e os outros valores", () => {
    const year = { note: "negative_ebitda", facts: [{ ...fact("2024", null, "multiple"), key: true }] };
    expect(text.noteText(bare("debt", "unmet", year), money)).toBe("O EBITDA de 2024 foi zero ou negativo: não houve geração de caixa para pagar a dívida.");
    expect(text.noteText(bare("debt", "met", year), money)).toBe("O EBITDA de 2024 foi zero ou negativo, e a empresa tinha mais caixa que dívida.");
    expect(text.noteText(bare("debt", "met", { note: "negative_ebitda" }), money)).toContain("O EBITDA de um dos anos");
    expect(text.noteText(bare("profit", "caution", { note: "recently_listed", listed_years: 6.8 }), money)).toBe("O estado saiu do tempo em bolsa: 6 anos.");
    expect(text.noteText(bare("profit", "caution", { note: "recently_listed" }), money)).toBe("O estado saiu do tempo em bolsa.");
    expect(text.noteText(criterionOf("FAKE11", "leverage"), money)).toMatch(/^O fundo também tem R\$/);
    expect(text.noteText(bare("leverage", "met", { note: "other_payables" }), money)).toContain("também tem “outros valores a pagar”");
  });

  it("a governança diz o nível e o tipo do papel, e nada sem o dado", () => {
    expect(text.governanceText(criterionOf("FORT3", "tag_along"))).toBe("Novo Mercado · ação ON");
    expect(text.governanceText(bare("tag_along", "missing"))).toBe("");
  });
});

describe("neutralidade: o selo informa", () => {
  const written = (): string[] => {
    const reasons = SEAL_REASONS.flatMap((reason) => ALL_CRITERIA.map((c) => text.reasonText(bare(c, "missing", { reason }), money)));
    const notes = SEAL_NOTES.flatMap((note) => ALL_CRITERIA.map((c) => text.noteText(bare(c, "caution", { note }), money)));
    const lines = ["FORT3", "BETA3", "HIBR11"].flatMap((symbol) => ALL_CRITERIA.flatMap((c) => {
      try {
        return [text.limitLine(criterionOf(symbol, c))];
      } catch {
        return [];
      }
    }));
    return [...strings(Object.values(text).filter((v) => typeof v !== "function")), ...reasons, ...notes, ...lines];
  };

  it("nenhum texto aconselha nem julga", () => {
    setSealScenario("normal");
    const texts = written();
    expect(texts.length).toBeGreaterThan(100);
    expect(texts.map((t) => t.replace(ALLOWED, "")).filter((t) => ADVICE.test(t))).toEqual([]);
  });

  it("“nota” nunca aparece sozinha: a frase diz de que nota fala", () => {
    // "na aba Nota" é o nome da aba do ETF; "sua nota" é a fonte, ao lado do nome do critério.
    const alone = written().filter((t) => /\bnotas?\b/i.test(t) && !/estabilidade|calcula a nota|nota calculada|cada nota|muda a nota|aba Nota|nota do ativo|sua nota|sem nota|a nota é sua/i.test(t));
    expect(alone).toEqual([]);
  });

  it("os nomes antigos da nota não voltam em texto nenhum", () => {
    expect(written().filter((t) => /perene|nota de segmento/i.test(t))).toEqual([]);
  });

  it("nenhum texto é só um traço", () => {
    expect(written().filter((t) => /^[—–-]$/.test(t.trim()))).toEqual([]);
  });
});
