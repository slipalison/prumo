import { describe, expect, it } from "vitest";
import type { SealCriterion, SealFact } from "../../api/sealTypes";
import { createMoney } from "../../lib/money";
import { ADVICE } from "../../test/riskPages";
import { patchSeal, setTagAlong, TAG_ALONG_CASES, fakeSeal, type TagAlongSeed } from "../../test/sealFake";
import { bare, criterionOf } from "../../test/sealSamples";
import { compareCell, figureOf, reasonLine, tagAlongReadings } from "./sealStory";
import { limitLine, noteText, sourceLine, STATUTE_NOTE, valueText } from "./sealText";

/*
 * O tag along que a empresa declarou em 2022 (docs/selo.md, "Tag along"): os
 * treze casos, letra por letra, com os limites padrão. As leituras do HOLD4 são
 * inventadas.
 */

const money = createMoney(false);

function tagAlong(readings: TagAlongSeed): SealCriterion {
  setTagAlong("HOLD4", readings);
  return criterionOf("HOLD4", "tag_along");
}

/** "fonte: resposta", como a coluna mostra. */
const linesOf = (criterion: SealCriterion) => tagAlongReadings(criterion)?.lines.map(({ source, word, rest }) => `${source} | ${word}${rest}`);

const REPORT = "Informe de governança · 29/07/2026 | ";
const YES = `${REPORT}Sim: a oferta vai a todas as ações, pelo mesmo preço`;
const PARTIALLY = `${REPORT}Parcialmente: a empresa segue a prática em parte, e o informe não separa ON de PN`;
const NO = `${REPORT}Não: a oferta não vai a todas as ações pelo mesmo preço`;
const UNREAD = "Informe de governança | Ainda não lido na CVM";
const INDEX = "Lista da B3 (ITAG) · 22/12/2026 | ";
const LISTED = `${INDEX}Está na lista: tem mais tag along do que a lei obriga; a lista não diz quanto`;
const NOT_LISTED = `${INDEX}Não está na lista: não prova nada, porque nem todo papel com tag along entra nela`;
const FORM = "Formulário de Referência de 2022 | ";
const EIGHTY = `${FORM}80% do preço por ação pago ao controlador`;
const HUNDRED = `${FORM}100% do preço por ação pago ao controlador`;
const ZERO = `${FORM}0%: sem tag along para este papel`;

const CHECKED = "declarado em 2022 e conferido em 2026";
const OTHERS = "O que as outras fontes dizem";
const EACH = "O que cada fonte diz";
const CLASH = "fontes não combinam";

type Numbered = [n: keyof typeof TAG_ALONG_CASES, state: string, main: string, title: string, lines: string[]];
type Unnumbered = [n: keyof typeof TAG_ALONG_CASES, reason: string, lines: string[], note: string, compare: string];

describe("com número: ele, a data colada e o que as outras fontes dizem", () => {
  it.each<Numbered>([
    ["1", "met", "100%", OTHERS, [YES, LISTED]],
    ["2", "met", "100%", OTHERS, [YES, NOT_LISTED]],
    ["3", "met", "100%", OTHERS, [PARTIALLY, NOT_LISTED]],
    ["4", "met", "100%", EACH, [`${FORM}300% do preço por ação pago ao controlador (3 vezes). No selo, conta como 100%`, YES, LISTED]],
    ["5", "caution", "80%", OTHERS, [NO, NOT_LISTED]],
    ["5b", "caution", "80%", OTHERS, [PARTIALLY, NOT_LISTED]],
    ["6", "unmet", "0%", OTHERS, [NO, NOT_LISTED]],
    ["11", "met", "100%", OTHERS, [YES, "Lista da B3 (ITAG) | Não lida agora: a última leitura foi em 09/12/2026"]],
  ])("caso %s", (n, state, main, title, lines) => {
    const criterion = tagAlong(TAG_ALONG_CASES[n]);
    expect(criterion.state).toBe(state);
    expect(figureOf(criterion)).toEqual({ main, detail: CHECKED });
    expect(reasonLine(criterion, money)).toBe("");
    expect(tagAlongReadings(criterion)?.title).toBe(title);
    expect(linesOf(criterion)).toEqual(lines);
    expect(noteText(criterion, money)).toBe("");
    expect(limitLine(criterion)).toBe("Atende a partir de 100%; atenção a partir de 80%");
    expect(sourceLine(criterion)).toBe("10/11/2022 · Formulário de Referência de 2022, na CVM");
    // Nem no Comparar o número aparece sem o ano dele.
    expect(compareCell(fakeSeal("HOLD4"), "tag_along")?.detail).toBe(`${main}, declarado em 2022`);
  });
});

describe("sem número: o motivo no lugar dele, e as leituras à vista", () => {
  it.each<Unnumbered>([
    ["7", "O percentual de 2022 (80%) não combina com a resposta da empresa em 2026: “Sim” seria 100%.", [EIGHTY, YES, NOT_LISTED], STATUTE_NOTE, CLASH],
    ["8", "O percentual de 2022 (0%) não combina com a resposta da empresa em 2026: “Parcialmente” é mais que zero.", [ZERO, PARTIALLY, NOT_LISTED], STATUTE_NOTE, CLASH],
    ["9", "O percentual de 2022 (0%) não combina com a lista da B3 de 22/12/2026, que traz este papel.", [ZERO, NO, LISTED], STATUTE_NOTE, CLASH],
    [
      "10",
      "A empresa declarou 100% em 2022, mas não há informe de governança recente na CVM para conferir se ainda vale.",
      [HUNDRED, "Informe de governança | Sem informe recente na CVM", NOT_LISTED],
      STATUTE_NOTE,
      "sem informe para conferir",
    ],
    [
      "10b",
      "A empresa declarou 100% em 2022, mas o informe de governança de 2026 veio sem a resposta que diria se ainda vale.",
      [HUNDRED, `${REPORT}Sem resposta: o informe foi entregue sem esse item`, NOT_LISTED],
      STATUTE_NOTE,
      "sem informe para conferir",
    ],
    [
      "12",
      "O Formulário de Referência de 2022, o último com esse percentual na CVM, não traz um para este papel.",
      [`${FORM}Sem percentual para este papel`, NO, NOT_LISTED],
      STATUTE_NOTE,
      "sem percentual de 2022",
    ],
    ["13", "O Prumo ainda não leu, na CVM, os documentos de onde sai o tag along de PN e unit.", [UNREAD, NOT_LISTED], "", "ainda não lido"],
    [
      "13b",
      "A empresa declarou 100% em 2022, mas o Prumo ainda não leu, na CVM, o informe de governança que diria se ainda vale.",
      [HUNDRED, UNREAD, "Lista da B3 (ITAG) | Ainda não lida"],
      "",
      "ainda não lido",
    ],
  ])("caso %s", (n, reason, lines, note, compare) => {
    const criterion = tagAlong(TAG_ALONG_CASES[n]);
    expect(criterion.state).toBe("missing");
    expect(figureOf(criterion)).toBeNull();
    expect(reasonLine(criterion, money)).toBe(reason);
    expect(tagAlongReadings(criterion)?.title).toBe(EACH);
    expect(linesOf(criterion)).toEqual(lines);
    expect(noteText(criterion, money)).toBe(note);
    expect(compareCell(fakeSeal("HOLD4"), "tag_along")?.detail).toBe(compare);
  });

  it("“Não” com 100% declarado também não combina", () => {
    const criterion = tagAlong({ declared: 100, report: "no", itag: "listed" });
    expect(reasonLine(criterion, money)).toBe("O percentual de 2022 (100%) não combina com a resposta da empresa em 2026: “Não” é menos que 100%.");
  });
});

describe("fatos que faltam, sobram ou não se conhecem", () => {
  const fact = (label: string, value: string | null, date?: string): SealFact => ({ label, value, unit: "text", key: false, ...(date ? { date } : {}) });
  const declared = (value: string | null) => fact("declared", value, "2022-11-10");
  const conflict = (...facts: SealFact[]) => reasonLine(bare("tag_along", "missing", { reason: "tag_along_conflict", facts }), money);

  it("os limites da pessoa mudam o estado; o texto do número não muda", () => {
    patchSeal({ limits: { tag_along_met_min: 80, tag_along_caution_min: 80 } });
    const criterion = tagAlong(TAG_ALONG_CASES["5"]);
    expect(criterion.state).toBe("met");
    expect(figureOf(criterion)).toEqual({ main: "80%", detail: CHECKED });
  });

  it("acima de 100%: quantas vezes, com casa só se houver, e o singular abaixo de duas", () => {
    const first = (percent: number) => linesOf(tagAlong({ declared: percent, report: "yes", itag: "listed" }))?.[0];
    expect(first(150)).toBe(`${FORM}150% do preço por ação pago ao controlador (1,5 vez). No selo, conta como 100%`);
    expect(first(250)).toContain("250% do preço por ação pago ao controlador (2,5 vezes).");
    expect(first(3500)).toContain("(35 vezes)");
  });

  it("percentual quebrado sai como a empresa declarou, igual em todo lugar", () => {
    expect(valueText(tagAlong({ declared: 87.5, report: "partially", itag: "not_listed" }))).toBe("87,5%");
    expect(reasonLine(tagAlong({ declared: 87.5, report: "yes", itag: "not_listed" }), money)).toContain("O percentual de 2022 (87,5%)");
  });

  it("informe sem data: o texto não inventa o ano", () => {
    const criterion = bare("tag_along", "met", { value: 100, unit: "percent", facts: [declared("100"), fact("governance_report", "yes"), fact("itag", "listed")] });
    expect(figureOf(criterion)?.detail).toBe("declarado em 2022 e conferido depois");
    expect(linesOf(criterion)?.map((line) => line.split(" | ")[0])).toEqual(["Informe de governança", "Lista da B3 (ITAG)"]);
    expect(conflict(declared("80"), fact("governance_report", "yes"))).toBe(
      "O percentual de 2022 (80%) não combina com a resposta mais nova da empresa: “Sim” seria 100%.",
    );
    expect(conflict(declared("0"), fact("governance_report", "no"), fact("itag", "listed"))).toBe(
      "O percentual de 2022 (0%) não combina com a lista da B3, que traz este papel.",
    );
  });

  it("conflito que os fatos não explicam: a frase de reserva", () => {
    const reserve = "O percentual declarado em 2022 não combina com o que se leu depois.";
    expect(conflict()).toBe(reserve);
    expect(conflict(declared("50"), fact("governance_report", "resposta_nova"), fact("itag", "listed"))).toBe(reserve);
  });

  it("valor que a tela não conhece não vira linha; as outras continuam", () => {
    const facts = [declared("meio"), fact("governance_report", "resposta_nova", "2026-07-29"), fact("itag", "listed", "2026-12-22")];
    expect(linesOf(bare("tag_along", "missing", { reason: "tag_along_conflict", facts }))).toEqual([LISTED]);
    expect(tagAlongReadings(bare("tag_along", "missing", { facts: [declared("-1")] }))).toBeNull();
  });

  it("sem os três fatos (selo de antes desta versão), a frase de antes, sem lista nem observação", () => {
    const old = criterionOf("ITSA4", "tag_along");
    expect(reasonLine(old, money)).toBe("Em ação PN e unit fora do Novo Mercado e do Nível 2, o tag along está no estatuto da empresa. O Prumo não tem esse número.");
    expect(tagAlongReadings(old)).toBeNull();
    expect(noteText(old, money)).toBe("");
  });

  it("ON, Novo Mercado e Nível 2 não mudam", () => {
    for (const [symbol, main, detail] of [
      ["FORT3", "100%", "Novo Mercado · ação ON"],
      ["ALFA4", "100%", "Nível 2 · ação PN"],
      ["DELT3", "80%", "fora dos níveis de governança da B3 · ação ON"],
    ] as const) {
      const criterion = criterionOf(symbol, "tag_along");
      expect(figureOf(criterion), symbol).toEqual({ main, detail });
      expect(tagAlongReadings(criterion), symbol).toBeNull();
      expect(compareCell(fakeSeal(symbol), "tag_along")?.detail, symbol).toBe(main);
      expect(sourceLine(criterion), symbol).toBe("nível de governança na B3");
    }
    expect(noteText(criterionOf("DELT3", "tag_along"), money)).toBe("Pelo menos 80%, o mínimo da lei para ação ON.");
  });

  it("nenhuma leitura aconselha nem julga", () => {
    const written = Object.values(TAG_ALONG_CASES).flatMap((readings) => {
      const criterion = tagAlong(readings);
      return [reasonLine(criterion, money), noteText(criterion, money), figureOf(criterion)?.detail ?? "", ...(linesOf(criterion) ?? [])];
    });
    expect(written.filter((line) => ADVICE.test(line))).toEqual([]);
  });
});
